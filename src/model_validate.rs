// SPDX-License-Identifier: MPL-2.0

//! Bounded GGUF metadata and tensor-table structure checks.
//!
//! Tensor payloads are not read. A successful report is not a weight-integrity,
//! model-authenticity, or runtime-compatibility result.

use crate::model::{parse_gguf_header, ModelHeader};
use std::collections::HashSet;
use std::fs::File;
use std::io::Read;
use std::path::Path;

const MAX_SCAN_BYTES: u64 = 64 * 1024 * 1024;
const MAX_METADATA_ENTRIES: u64 = 65_536;
const MAX_TENSORS: u64 = 65_536;
const MAX_KEY_BYTES: u64 = 1024;
const MAX_TOTAL_METADATA_KEY_BYTES: u64 = 4 * 1024 * 1024;
const MAX_TENSOR_NAME_BYTES: u64 = 64;
const MAX_TOTAL_TENSOR_NAME_BYTES: u64 = 4 * 1024 * 1024;
const MAX_ARRAY_ITEMS: u64 = 1_000_000;
const MAX_ALIGNMENT: u32 = 1024 * 1024;
const DEFAULT_ALIGNMENT: u32 = 32;
const SKIP_BUFFER_SIZE: usize = 8 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TensorLayout {
    block_elements: u64,
    block_bytes: u64,
}

// GGML type ids and block sizes are taken from ggml-org/llama.cpp's public
// ggml.h and ggml-common.h definitions. Removed ids stay unsupported.
fn tensor_layout(type_id: u32) -> Option<TensorLayout> {
    let (block_elements, block_bytes) = match type_id {
        0 => (1, 4),   // F32
        1 => (1, 2),   // F16
        2 => (32, 18), // Q4_0
        3 => (32, 20), // Q4_1
        6 => (32, 22), // Q5_0
        7 => (32, 24), // Q5_1
        8 => (32, 34), // Q8_0
        9 => (32, 40), // Q8_1
        10 => (256, 84),
        11 => (256, 110),
        12 => (256, 144),
        13 => (256, 176),
        14 => (256, 210),
        15 => (256, 292),
        16 => (256, 66),
        17 => (256, 74),
        18 => (256, 98),
        19 => (256, 50),
        20 => (32, 18),
        21 => (256, 110),
        22 => (256, 82),
        23 => (256, 136),
        24 => (1, 1),
        25 => (1, 2),
        26 => (1, 4),
        27 => (1, 8),
        28 => (1, 8),
        29 => (256, 56),
        30 => (1, 2),
        34 => (256, 54),
        35 => (256, 66),
        39 => (32, 17),
        40 => (64, 36),
        41 => (128, 18),
        42 => (64, 18),
        _ => return None,
    };
    Some(TensorLayout {
        block_elements,
        block_bytes,
    })
}

pub struct ValidationReport {
    pub header: ModelHeader,
    pub metadata_entries_scanned: u64,
    pub metadata_bytes_traversed: u64,
    pub tensor_entries_scanned: u64,
    pub alignment_bytes: u32,
    pub tensor_data_offset_bytes: u64,
    pub maximum_tensor_end_offset_bytes: u64,
}

struct BoundedReader<'a, R> {
    reader: &'a mut R,
    length: u64,
    position: u64,
}

impl<R: Read> BoundedReader<'_, R> {
    fn advance(&self, bytes: u64) -> Option<u64> {
        let end = self.position.checked_add(bytes)?;
        if end > MAX_SCAN_BYTES || end > self.length {
            None
        } else {
            Some(end)
        }
    }

    fn chunk<const N: usize>(&mut self) -> Option<[u8; N]> {
        let end = self.advance(u64::try_from(N).ok()?)?;
        let mut buffer = [0u8; N];
        self.reader.read_exact(&mut buffer).ok()?;
        self.position = end;
        Some(buffer)
    }

    fn skip(&mut self, bytes: u64) -> Option<()> {
        let end = self.advance(bytes)?;
        let mut remaining = bytes;
        let mut buffer = [0u8; SKIP_BUFFER_SIZE];
        while remaining > 0 {
            let chunk = usize::try_from(remaining.min(buffer.len() as u64)).ok()?;
            let read = self.reader.read(&mut buffer[..chunk]).ok()?;
            if read == 0 {
                return None;
            }
            let read = u64::try_from(read).ok()?;
            self.position = self.position.checked_add(read)?;
            remaining -= read;
        }
        debug_assert_eq!(self.position, end);
        Some(())
    }

    fn skip_utf8(&mut self, bytes: u64) -> Option<()> {
        let end = self.advance(bytes)?;
        let mut remaining = bytes;
        let mut pending = 0usize;
        let mut buffer = [0u8; SKIP_BUFFER_SIZE + 3];
        while remaining > 0 {
            let chunk = usize::try_from(remaining.min(SKIP_BUFFER_SIZE as u64)).ok()?;
            let mut read = 0usize;
            while read < chunk {
                let start = pending.checked_add(read)?;
                let stop = pending.checked_add(chunk)?;
                let count = self.reader.read(&mut buffer[start..stop]).ok()?;
                if count == 0 {
                    return None;
                }
                self.position = self.position.checked_add(u64::try_from(count).ok()?)?;
                read = read.checked_add(count)?;
            }
            remaining = remaining.checked_sub(u64::try_from(read).ok()?)?;

            let total = pending.checked_add(read)?;
            let valid = match std::str::from_utf8(&buffer[..total]) {
                Ok(_) => total,
                Err(error) if error.error_len().is_none() => error.valid_up_to(),
                Err(_) => return None,
            };
            pending = total.checked_sub(valid)?;
            if pending > 3 {
                return None;
            }
            buffer.copy_within(valid..total, 0);
        }
        if pending != 0 {
            return None;
        }
        debug_assert_eq!(self.position, end);
        Some(())
    }

    fn read_u8(&mut self) -> Option<u8> {
        Some(self.chunk::<1>()?[0])
    }

    fn read_u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.chunk()?))
    }

    fn read_u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.chunk()?))
    }

    fn short_string(&mut self, maximum: u64) -> Option<String> {
        let size = self.read_u64()?;
        if size > maximum {
            return None;
        }
        let size = usize::try_from(size).ok()?;
        let end = self.advance(u64::try_from(size).ok()?)?;
        let mut bytes = vec![0u8; size];
        self.reader.read_exact(&mut bytes).ok()?;
        self.position = end;
        String::from_utf8(bytes).ok()
    }

    fn skip_string(&mut self) -> Option<()> {
        let size = self.read_u64()?;
        self.skip_utf8(size)
    }

    fn skip_value(&mut self, kind: u32) -> Option<()> {
        match kind {
            0 | 1 => self.skip(1),
            2 | 3 => self.skip(2),
            4..=6 => self.skip(4),
            7 => (self.read_u8()? <= 1).then_some(()),
            8 => self.skip_string(),
            10..=12 => self.skip(8),
            9 => {
                let element_kind = self.read_u32()?;
                let count = self.read_u64()?;
                if count > MAX_ARRAY_ITEMS {
                    return None;
                }
                match element_kind {
                    0 | 1 => self.skip(count),
                    2 | 3 => self.skip(count.checked_mul(2)?),
                    4..=6 => self.skip(count.checked_mul(4)?),
                    7 => {
                        for _ in 0..count {
                            if self.read_u8()? > 1 {
                                return None;
                            }
                        }
                        Some(())
                    }
                    8 => {
                        for _ in 0..count {
                            self.skip_string()?;
                        }
                        Some(())
                    }
                    10..=12 => self.skip(count.checked_mul(8)?),
                    _ => None, // Nested arrays and unknown types are unsupported.
                }
            }
            _ => None,
        }
    }
}

#[derive(Clone, Copy)]
struct TensorExtent {
    start: u64,
    end: u64,
}

fn align_up(value: u64, alignment: u32) -> Option<u64> {
    let alignment = u64::from(alignment);
    let remainder = value % alignment;
    value.checked_add(if remainder == 0 {
        0
    } else {
        alignment - remainder
    })
}

pub fn validate_reader<R: Read>(
    reader: &mut R,
    length: u64,
) -> Result<ValidationReport, &'static str> {
    let mut input = BoundedReader {
        reader,
        length,
        position: 0,
    };
    let header_bytes = input
        .chunk::<24>()
        .ok_or("cannot read complete GGUF structure within resource limits")?;
    let header = parse_gguf_header(&header_bytes)?;
    let metadata_count = header.metadata_entry_count;
    let tensor_count = header.tensor_count;
    if metadata_count > MAX_METADATA_ENTRIES || tensor_count > MAX_TENSORS {
        return Err("GGUF table count exceeds validation limits");
    }

    let mut alignment = DEFAULT_ALIGNMENT;
    let mut alignment_seen = false;
    let metadata_capacity = usize::try_from(metadata_count)
        .map_err(|_| "GGUF metadata count exceeds validation limits")?;
    let mut metadata_keys = HashSet::new();
    metadata_keys
        .try_reserve(metadata_capacity)
        .map_err(|_| "insufficient memory for bounded GGUF validation")?;
    let mut total_metadata_key_bytes = 0u64;
    for _ in 0..metadata_count {
        let key = input
            .short_string(MAX_KEY_BYTES)
            .ok_or("invalid GGUF metadata within validation limits")?;
        if !key.is_ascii() {
            return Err("invalid GGUF metadata key");
        }
        total_metadata_key_bytes = total_metadata_key_bytes
            .checked_add(u64::try_from(key.len()).map_err(|_| "invalid GGUF metadata key")?)
            .ok_or("GGUF metadata-key resource limit exceeded")?;
        if total_metadata_key_bytes > MAX_TOTAL_METADATA_KEY_BYTES {
            return Err("GGUF metadata-key resource limit exceeded");
        }
        let alignment_key = key == "general.alignment";
        if !metadata_keys.insert(key) {
            return Err("duplicate GGUF metadata key");
        }
        let kind = input
            .read_u32()
            .ok_or("invalid GGUF metadata within validation limits")?;
        if alignment_key {
            if alignment_seen || kind != 4 {
                return Err("invalid or duplicate GGUF alignment metadata");
            }
            let value = input.read_u32().ok_or("invalid GGUF alignment metadata")?;
            if value < 8 || value % 8 != 0 || value > MAX_ALIGNMENT {
                return Err("GGUF alignment exceeds supported limits");
            }
            alignment = value;
            alignment_seen = true;
        } else {
            input
                .skip_value(kind)
                .ok_or("invalid GGUF metadata within validation limits")?;
        }
    }
    let metadata_bytes_traversed = input.position.saturating_sub(24);

    let tensor_capacity =
        usize::try_from(tensor_count).map_err(|_| "GGUF tensor count exceeds validation limits")?;
    let mut extents = Vec::new();
    extents
        .try_reserve_exact(tensor_capacity)
        .map_err(|_| "insufficient memory for bounded GGUF validation")?;
    let mut names = HashSet::new();
    names
        .try_reserve(tensor_capacity)
        .map_err(|_| "insufficient memory for bounded GGUF validation")?;
    let mut total_name_bytes = 0u64;

    for _ in 0..tensor_count {
        let name = input
            .short_string(MAX_TENSOR_NAME_BYTES)
            .ok_or("invalid GGUF tensor table within validation limits")?;
        if name.is_empty() {
            return Err("invalid GGUF tensor name");
        }
        total_name_bytes = total_name_bytes
            .checked_add(u64::try_from(name.len()).map_err(|_| "invalid GGUF tensor name")?)
            .ok_or("GGUF tensor-name resource limit exceeded")?;
        if total_name_bytes > MAX_TOTAL_TENSOR_NAME_BYTES {
            return Err("GGUF tensor-name resource limit exceeded");
        }
        if !names.insert(name) {
            return Err("duplicate GGUF tensor name");
        }

        let dimension_count = input.read_u32().ok_or("invalid GGUF tensor dimensions")?;
        if !(1..=4).contains(&dimension_count) {
            return Err("unsupported GGUF tensor dimension count");
        }
        let dimension_count = usize::try_from(dimension_count)
            .map_err(|_| "unsupported GGUF tensor dimension count")?;
        let mut dimensions = [1u64; 4];
        for dimension in &mut dimensions[..dimension_count] {
            *dimension = input.read_u64().ok_or("invalid GGUF tensor dimensions")?;
            if *dimension == 0 {
                return Err("invalid zero-sized GGUF tensor dimension");
            }
        }

        let type_id = input.read_u32().ok_or("invalid GGUF tensor type")?;
        let layout = tensor_layout(type_id).ok_or("unsupported GGUF tensor encoding")?;
        let offset = input.read_u64().ok_or("invalid GGUF tensor offset")?;
        if offset % u64::from(alignment) != 0 {
            return Err("GGUF tensor offset is not aligned");
        }
        if dimensions[0] % layout.block_elements != 0 {
            return Err("GGUF tensor row is incompatible with its type");
        }

        let row_bytes = (dimensions[0] / layout.block_elements)
            .checked_mul(layout.block_bytes)
            .ok_or("GGUF tensor size overflows")?;
        let mut rows = 1u64;
        for dimension in &dimensions[1..dimension_count] {
            rows = rows
                .checked_mul(*dimension)
                .ok_or("GGUF tensor size overflows")?;
        }
        let byte_length = row_bytes
            .checked_mul(rows)
            .ok_or("GGUF tensor size overflows")?;
        let end = offset
            .checked_add(byte_length)
            .ok_or("GGUF tensor extent overflows")?;
        extents.push(TensorExtent { start: offset, end });
    }

    let tensor_data_offset_bytes =
        align_up(input.position, alignment).ok_or("GGUF tensor-data offset overflows")?;
    let alignment_padding = tensor_data_offset_bytes
        .checked_sub(input.position)
        .ok_or("GGUF tensor-data offset is invalid")?;
    input
        .skip(alignment_padding)
        .ok_or("GGUF tensor table or alignment padding is truncated")?;
    let tensor_payload_length = length
        .checked_sub(tensor_data_offset_bytes)
        .ok_or("GGUF tensor-data offset exceeds file length")?;

    extents.sort_unstable_by_key(|extent| extent.start);
    let mut preceding_end = 0u64;
    let mut maximum_tensor_end_offset_bytes = 0u64;
    for extent in &extents {
        if extent.start < preceding_end {
            return Err("GGUF tensor extents overlap");
        }
        if extent.end > tensor_payload_length {
            return Err("GGUF tensor extent exceeds file length");
        }
        preceding_end = extent.end;
        maximum_tensor_end_offset_bytes = maximum_tensor_end_offset_bytes.max(extent.end);
    }

    Ok(ValidationReport {
        header,
        metadata_entries_scanned: metadata_count,
        metadata_bytes_traversed,
        tensor_entries_scanned: tensor_count,
        alignment_bytes: alignment,
        tensor_data_offset_bytes,
        maximum_tensor_end_offset_bytes,
    })
}

pub fn validate_file(path: &Path) -> Result<ValidationReport, &'static str> {
    let selected =
        std::fs::symlink_metadata(path).map_err(|_| "selected model cannot be inspected")?;
    if !selected.file_type().is_file() {
        return Err("selected model must be a regular file, not a link or device");
    }
    let mut file = File::open(path).map_err(|_| "selected model cannot be opened")?;
    let current = file
        .metadata()
        .map_err(|_| "selected model metadata is unavailable")?;
    if !current.is_file() {
        return Err("selected model is not a regular file");
    }
    validate_reader(&mut file, current.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{self, Cursor};

    #[derive(Clone)]
    struct Tensor {
        name: String,
        dimensions: Vec<u64>,
        type_id: u32,
        offset: u64,
    }

    fn append_string(data: &mut Vec<u8>, value: &str) {
        data.extend_from_slice(&(value.len() as u64).to_le_bytes());
        data.extend_from_slice(value.as_bytes());
    }

    fn file_with_metadata_string(value: &[u8], array: bool) -> Vec<u8> {
        let mut bytes = b"GGUF".to_vec();
        bytes.extend_from_slice(&3u32.to_le_bytes());
        bytes.extend_from_slice(&0u64.to_le_bytes());
        bytes.extend_from_slice(&1u64.to_le_bytes());
        append_string(&mut bytes, "example.value");
        if array {
            bytes.extend_from_slice(&9u32.to_le_bytes());
            bytes.extend_from_slice(&8u32.to_le_bytes());
            bytes.extend_from_slice(&1u64.to_le_bytes());
        } else {
            bytes.extend_from_slice(&8u32.to_le_bytes());
        }
        bytes.extend_from_slice(&(value.len() as u64).to_le_bytes());
        bytes.extend_from_slice(value);
        bytes.resize(
            bytes.len().div_ceil(DEFAULT_ALIGNMENT as usize) * DEFAULT_ALIGNMENT as usize,
            0,
        );
        bytes
    }

    fn append_alignment(data: &mut Vec<u8>, alignment: u32) {
        append_string(data, "general.alignment");
        data.extend_from_slice(&4u32.to_le_bytes());
        data.extend_from_slice(&alignment.to_le_bytes());
    }

    fn file_with_tensors(
        tensors: &[Tensor],
        alignment: Option<u32>,
        payload_bytes: u64,
    ) -> Vec<u8> {
        let mut data = b"GGUF".to_vec();
        data.extend_from_slice(&3u32.to_le_bytes());
        data.extend_from_slice(&(tensors.len() as u64).to_le_bytes());
        data.extend_from_slice(&(if alignment.is_some() { 1u64 } else { 0u64 }).to_le_bytes());
        if let Some(alignment) = alignment {
            append_alignment(&mut data, alignment);
        }
        for tensor in tensors {
            append_string(&mut data, &tensor.name);
            data.extend_from_slice(&(tensor.dimensions.len() as u32).to_le_bytes());
            for dimension in &tensor.dimensions {
                data.extend_from_slice(&dimension.to_le_bytes());
            }
            data.extend_from_slice(&tensor.type_id.to_le_bytes());
            data.extend_from_slice(&tensor.offset.to_le_bytes());
        }
        let alignment = u64::from(alignment.unwrap_or(DEFAULT_ALIGNMENT));
        let data_start = data.len().div_ceil(alignment as usize) * alignment as usize;
        data.resize(data_start, 0);
        data.resize(data_start + payload_bytes as usize, 0xA5);
        data
    }

    fn tensor(name: &str, dimensions: &[u64], type_id: u32, offset: u64) -> Tensor {
        Tensor {
            name: name.to_owned(),
            dimensions: dimensions.to_vec(),
            type_id,
            offset,
        }
    }

    fn validate(bytes: &[u8]) -> Result<ValidationReport, &'static str> {
        validate_reader(&mut Cursor::new(bytes), bytes.len() as u64)
    }

    #[test]
    fn supports_current_non_deprecated_ggml_type_layouts() {
        let known = [
            (0, 1, 4),
            (1, 1, 2),
            (2, 32, 18),
            (3, 32, 20),
            (6, 32, 22),
            (7, 32, 24),
            (8, 32, 34),
            (9, 32, 40),
            (10, 256, 84),
            (11, 256, 110),
            (12, 256, 144),
            (13, 256, 176),
            (14, 256, 210),
            (15, 256, 292),
            (16, 256, 66),
            (17, 256, 74),
            (18, 256, 98),
            (19, 256, 50),
            (20, 32, 18),
            (21, 256, 110),
            (22, 256, 82),
            (23, 256, 136),
            (24, 1, 1),
            (25, 1, 2),
            (26, 1, 4),
            (27, 1, 8),
            (28, 1, 8),
            (29, 256, 56),
            (30, 1, 2),
            (34, 256, 54),
            (35, 256, 66),
            (39, 32, 17),
            (40, 64, 36),
            (41, 128, 18),
            (42, 64, 18),
        ];
        for (type_id, block_elements, block_bytes) in known {
            assert_eq!(
                tensor_layout(type_id),
                Some(TensorLayout {
                    block_elements,
                    block_bytes,
                }),
                "incorrect block layout for GGML type {type_id}"
            );
        }
        for removed_or_unknown in [4, 5, 31, 32, 33, 36, 37, 38, 43, u32::MAX] {
            assert_eq!(tensor_layout(removed_or_unknown), None);
        }
    }

    #[test]
    fn validates_metadata_tensor_table_alignment_and_extent_without_payload_reads() {
        let bytes = file_with_tensors(&[tensor("tensor", &[32], 2, 0)], Some(64), 18);
        let data_start = bytes.len() as u64 - 18;
        struct StopAtPayload<'a> {
            inner: Cursor<&'a [u8]>,
            boundary: u64,
        }
        impl Read for StopAtPayload<'_> {
            fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
                let position = self.inner.position();
                if position >= self.boundary {
                    return Err(io::Error::other("tensor payload must not be read"));
                }
                let allowed = usize::try_from((self.boundary - position).min(buffer.len() as u64))
                    .expect("bounded read size");
                self.inner.read(&mut buffer[..allowed])
            }
        }
        let mut reader = StopAtPayload {
            inner: Cursor::new(&bytes),
            boundary: data_start,
        };
        let report = validate_reader(&mut reader, bytes.len() as u64).unwrap();
        assert_eq!(report.metadata_entries_scanned, 1);
        assert_eq!(report.tensor_entries_scanned, 1);
        assert_eq!(report.alignment_bytes, 64);
        assert_eq!(report.tensor_data_offset_bytes, data_start);
        assert_eq!(report.maximum_tensor_end_offset_bytes, 18);
        assert_eq!(reader.inner.position(), data_start);
        assert!(!report.header.contents_validated);
    }

    #[test]
    fn rejects_tensor_extent_past_file_end() {
        let bytes = file_with_tensors(&[tensor("tensor", &[4], 0, 0)], None, 8);
        assert!(validate(&bytes).is_err());
    }

    #[test]
    fn rejects_unaligned_overlapping_duplicate_and_unknown_tensors() {
        let unaligned = file_with_tensors(&[tensor("tensor", &[4], 0, 1)], None, 32);
        assert!(validate(&unaligned).is_err());
        let overlap = file_with_tensors(
            &[tensor("first", &[4], 0, 0), tensor("second", &[4], 0, 0)],
            None,
            16,
        );
        assert!(validate(&overlap).is_err());
        let duplicate = file_with_tensors(
            &[tensor("same", &[4], 0, 0), tensor("same", &[4], 0, 16)],
            None,
            32,
        );
        assert!(validate(&duplicate).is_err());
        let unknown = file_with_tensors(&[tensor("tensor", &[4], 43, 0)], None, 16);
        assert!(validate(&unknown).is_err());
    }

    #[test]
    fn rejects_zero_dimensions_and_rows_incompatible_with_quantized_type() {
        assert!(validate(&file_with_tensors(&[tensor("zero", &[0], 0, 0)], None, 0)).is_err());
        assert!(validate(&file_with_tensors(&[tensor("row", &[33], 2, 0)], None, 18)).is_err());
    }

    #[test]
    fn rejects_invalid_duplicate_and_unbounded_metadata() {
        let duplicate_alignment = file_with_tensors(&[tensor("tensor", &[4], 0, 0)], Some(32), 16);
        // Add a second alignment entry and update the header count.
        let mut duplicate_alignment = duplicate_alignment;
        let mut extra = Vec::new();
        append_alignment(&mut extra, 64);
        let table_start = 24 + 8 + "general.alignment".len() + 4 + 4;
        duplicate_alignment.splice(table_start..table_start, extra);
        duplicate_alignment[16..24].copy_from_slice(&2u64.to_le_bytes());
        assert!(validate(&duplicate_alignment).is_err());

        let mut duplicate_key = b"GGUF".to_vec();
        duplicate_key.extend_from_slice(&3u32.to_le_bytes());
        duplicate_key.extend_from_slice(&0u64.to_le_bytes());
        duplicate_key.extend_from_slice(&2u64.to_le_bytes());
        for _ in 0..2 {
            append_string(&mut duplicate_key, "example.flag");
            duplicate_key.extend_from_slice(&7u32.to_le_bytes());
            duplicate_key.push(1);
        }
        duplicate_key.resize(duplicate_key.len().div_ceil(32) * 32, 0);
        assert!(validate(&duplicate_key).is_err());

        let mut invalid_boolean = b"GGUF".to_vec();
        invalid_boolean.extend_from_slice(&3u32.to_le_bytes());
        invalid_boolean.extend_from_slice(&0u64.to_le_bytes());
        invalid_boolean.extend_from_slice(&1u64.to_le_bytes());
        append_string(&mut invalid_boolean, "example.flag");
        invalid_boolean.extend_from_slice(&7u32.to_le_bytes());
        invalid_boolean.push(2);
        assert!(validate(&invalid_boolean).is_err());

        let mut oversized = b"GGUF".to_vec();
        oversized.extend_from_slice(&3u32.to_le_bytes());
        oversized.extend_from_slice(&0u64.to_le_bytes());
        oversized.extend_from_slice(&1u64.to_le_bytes());
        append_string(&mut oversized, "example.value");
        oversized.extend_from_slice(&8u32.to_le_bytes());
        oversized.extend_from_slice(&u64::MAX.to_le_bytes());
        assert!(validate(&oversized).is_err());
    }

    #[test]
    fn rejects_metadata_key_total_byte_budget() {
        let entry_count = MAX_TOTAL_METADATA_KEY_BYTES / MAX_KEY_BYTES + 1;
        let mut bytes = b"GGUF".to_vec();
        bytes.extend_from_slice(&3u32.to_le_bytes());
        bytes.extend_from_slice(&0u64.to_le_bytes());
        bytes.extend_from_slice(&entry_count.to_le_bytes());
        let prefix = "x".repeat(usize::try_from(MAX_KEY_BYTES).unwrap() - 8);
        for index in 0..entry_count {
            let key = format!("{prefix}{index:08}");
            append_string(&mut bytes, &key);
            bytes.extend_from_slice(&7u32.to_le_bytes());
            bytes.push(1);
        }
        assert_eq!(
            validate(&bytes).err(),
            Some("GGUF metadata-key resource limit exceeded")
        );
    }

    #[test]
    fn rejects_oversized_and_truncated_metadata_arrays() {
        let mut oversized = b"GGUF".to_vec();
        oversized.extend_from_slice(&3u32.to_le_bytes());
        oversized.extend_from_slice(&0u64.to_le_bytes());
        oversized.extend_from_slice(&1u64.to_le_bytes());
        append_string(&mut oversized, "example.array");
        oversized.extend_from_slice(&9u32.to_le_bytes());
        oversized.extend_from_slice(&0u32.to_le_bytes());
        oversized.extend_from_slice(&(MAX_ARRAY_ITEMS + 1).to_le_bytes());
        assert!(validate(&oversized).is_err());

        let mut truncated = b"GGUF".to_vec();
        truncated.extend_from_slice(&3u32.to_le_bytes());
        truncated.extend_from_slice(&0u64.to_le_bytes());
        truncated.extend_from_slice(&1u64.to_le_bytes());
        append_string(&mut truncated, "example.array");
        truncated.extend_from_slice(&9u32.to_le_bytes());
        truncated.extend_from_slice(&7u32.to_le_bytes());
        truncated.extend_from_slice(&1u64.to_le_bytes());
        assert!(validate(&truncated).is_err());
    }

    #[test]
    fn rejects_invalid_utf8_scalar_metadata_string() {
        let bytes = file_with_metadata_string(&[0xff], false);
        assert!(validate(&bytes).is_err());
    }

    #[test]
    fn rejects_invalid_utf8_metadata_string_array() {
        let bytes = file_with_metadata_string(&[0xc0, 0xaf], true);
        assert!(validate(&bytes).is_err());
    }

    #[test]
    fn rejects_incomplete_utf8_metadata_string() {
        let bytes = file_with_metadata_string(&[0xe2, 0x82], false);
        assert!(validate(&bytes).is_err());
    }

    #[test]
    fn accepts_utf8_sequence_across_skip_chunk_boundary() {
        let mut value = vec![b'x'; SKIP_BUFFER_SIZE - 1];
        value.extend_from_slice("€".as_bytes());
        let bytes = file_with_metadata_string(&value, false);
        assert!(validate(&bytes).is_ok());
    }

    #[test]
    fn handles_short_reads_and_valid_array_string_values() {
        let mut bytes = b"GGUF".to_vec();
        bytes.extend_from_slice(&3u32.to_le_bytes());
        bytes.extend_from_slice(&0u64.to_le_bytes());
        bytes.extend_from_slice(&1u64.to_le_bytes());
        append_string(&mut bytes, "example.array");
        bytes.extend_from_slice(&9u32.to_le_bytes());
        bytes.extend_from_slice(&8u32.to_le_bytes());
        bytes.extend_from_slice(&1u64.to_le_bytes());
        bytes.extend_from_slice(&3u64.to_le_bytes());
        bytes.extend_from_slice("€".as_bytes());
        bytes.resize(
            bytes.len().div_ceil(DEFAULT_ALIGNMENT as usize) * DEFAULT_ALIGNMENT as usize,
            0,
        );

        struct ShortReader<'a> {
            inner: Cursor<&'a [u8]>,
        }
        impl Read for ShortReader<'_> {
            fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
                let limit = buffer.len().min(1);
                self.inner.read(&mut buffer[..limit])
            }
        }

        let mut reader = ShortReader {
            inner: Cursor::new(&bytes),
        };
        let report = validate_reader(&mut reader, bytes.len() as u64).unwrap();
        assert_eq!(report.metadata_entries_scanned, 1);
        assert_eq!(reader.inner.position(), bytes.len() as u64);
    }

    #[test]
    fn tensor_and_metadata_counts_are_checked_before_allocation_or_iteration() {
        let mut too_many_tensors = b"GGUF".to_vec();
        too_many_tensors.extend_from_slice(&3u32.to_le_bytes());
        too_many_tensors.extend_from_slice(&(MAX_TENSORS + 1).to_le_bytes());
        too_many_tensors.extend_from_slice(&0u64.to_le_bytes());
        assert!(validate(&too_many_tensors).is_err());

        let mut too_many_metadata = b"GGUF".to_vec();
        too_many_metadata.extend_from_slice(&3u32.to_le_bytes());
        too_many_metadata.extend_from_slice(&0u64.to_le_bytes());
        too_many_metadata.extend_from_slice(&(MAX_METADATA_ENTRIES + 1).to_le_bytes());
        assert!(validate(&too_many_metadata).is_err());
    }
}
