// SPDX-License-Identifier: MPL-2.0

//! Bounded, read-only metadata discovery; never a complete model validation.

use crate::model::{parse_gguf_header, ModelHeader};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

const SCAN_LIMIT: u64 = 1024 * 1024;
const ENTRY_LIMIT: u64 = 128;
const KEY_LIMIT: u64 = 256;
const ARCH_LIMIT: u64 = 64;
const STRING_ARRAY_LIMIT: u64 = 4096;

pub struct Summary {
    pub header: ModelHeader,
    pub architecture: Option<String>,
    pub file_type: Option<u32>,
    pub metadata_entries_scanned: u64,
    pub metadata_scan_complete: bool,
    pub metadata_bytes_traversed: u64,
}

struct BoundedReader<'a, R> {
    reader: &'a mut R,
    length: u64,
    position: u64,
}

impl<'a, R: Read + Seek> BoundedReader<'a, R> {
    fn advance(&self, bytes: u64) -> Option<u64> {
        let end = self.position.checked_add(bytes)?;
        if end > SCAN_LIMIT || end > self.length {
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
        self.reader.seek(SeekFrom::Start(end)).ok()?;
        self.position = end;
        Some(())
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
        self.skip(size)
    }

    fn skip_value(&mut self, kind: u32) -> Option<()> {
        match kind {
            0 | 1 | 7 => self.skip(1),
            2 | 3 => self.skip(2),
            4..=6 => self.skip(4),
            8 => self.skip_string(),
            10..=12 => self.skip(8),
            9 => {
                let element_kind = self.read_u32()?;
                let count = self.read_u64()?;
                match element_kind {
                    0 | 1 | 7 => self.skip(count),
                    2 | 3 => self.skip(count.checked_mul(2)?),
                    4..=6 => self.skip(count.checked_mul(4)?),
                    10..=12 => self.skip(count.checked_mul(8)?),
                    8 if count <= STRING_ARRAY_LIMIT => {
                        for _ in 0..count {
                            self.skip_string()?;
                        }
                        Some(())
                    }
                    _ => None, // Nested arrays and unbounded string arrays are unsupported.
                }
            }
            _ => None,
        }
    }
}

pub fn summarize_reader<R: Read + Seek>(
    reader: &mut R,
    length: u64,
) -> Result<Summary, &'static str> {
    let mut input = BoundedReader {
        reader,
        length,
        position: 0,
    };
    let header_bytes = input.chunk::<24>().ok_or("cannot read model header")?;
    let header = parse_gguf_header(&header_bytes)?;
    let entries = header.metadata_entry_count;

    let mut architecture = None;
    let mut file_type = None;
    let mut scanned = 0u64;

    while scanned < entries && scanned < ENTRY_LIMIT {
        let parsed = (|| {
            let key = input.short_string(KEY_LIMIT)?;
            let kind = input.read_u32()?;
            if key == "general.architecture" && kind == 8 {
                let value = input.short_string(ARCH_LIMIT)?;
                // Whitelist conservative public identifiers; never expose names,
                // prompt templates, token strings, or arbitrary model metadata.
                let allowed = value.bytes().all(|byte| {
                    byte.is_ascii_lowercase()
                        || byte.is_ascii_digit()
                        || matches!(byte, b'_' | b'-')
                });
                if !value.is_empty() && allowed {
                    architecture = Some(value);
                }
            } else if key == "general.file_type" && kind == 4 {
                file_type = Some(input.read_u32()?);
            } else {
                input.skip_value(kind)?;
            }
            Some(())
        })();

        if parsed.is_none() {
            break;
        }
        scanned += 1;
    }

    Ok(Summary {
        header,
        architecture,
        file_type,
        metadata_entries_scanned: scanned,
        metadata_scan_complete: scanned == entries,
        metadata_bytes_traversed: input.position.saturating_sub(24),
    })
}

pub fn summarize_file(path: &Path) -> Result<Summary, &'static str> {
    let selected = std::fs::symlink_metadata(path)
        .map_err(|_| "selected model cannot be inspected")?;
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
    summarize_reader(&mut file, current.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn header(count: u64) -> Vec<u8> {
        let mut v = b"GGUF".to_vec();
        v.extend_from_slice(&3u32.to_le_bytes());
        v.extend_from_slice(&2u64.to_le_bytes());
        v.extend_from_slice(&count.to_le_bytes());
        v
    }

    fn entry_string(data: &mut Vec<u8>, key: &str, value: &str) {
        data.extend_from_slice(&(key.len() as u64).to_le_bytes());
        data.extend_from_slice(key.as_bytes());
        data.extend_from_slice(&8u32.to_le_bytes());
        data.extend_from_slice(&(value.len() as u64).to_le_bytes());
        data.extend_from_slice(value.as_bytes());
    }

    #[test]
    fn identifies_an_architecture_without_leaking_other_metadata() {
        let mut bytes = header(3);
        entry_string(&mut bytes, "general.name", "private-user-supplied-name");
        entry_string(&mut bytes, "general.architecture", "llama");
        bytes.extend_from_slice(&("general.file_type".len() as u64).to_le_bytes());
        bytes.extend_from_slice(b"general.file_type");
        bytes.extend_from_slice(&4u32.to_le_bytes());
        bytes.extend_from_slice(&15u32.to_le_bytes());

        let result = summarize_reader(&mut Cursor::new(&bytes), bytes.len() as u64).unwrap();
        assert_eq!(result.architecture.as_deref(), Some("llama"));
        assert_eq!(result.file_type, Some(15));
        assert!(result.metadata_scan_complete);
        assert_eq!(result.metadata_entries_scanned, 3);
        assert!(!result.header.contents_validated);
    }

    #[test]
    fn does_not_publish_free_form_or_invalid_architecture() {
        let mut bytes = header(1);
        entry_string(&mut bytes, "general.architecture", "someone@example.org");
        let result = summarize_reader(&mut Cursor::new(&bytes), bytes.len() as u64).unwrap();
        assert!(result.architecture.is_none());
        assert!(result.metadata_scan_complete);
    }

    #[test]
    fn oversized_metadata_is_reported_as_partial() {
        let mut bytes = header(1);
        bytes.extend_from_slice(&u64::MAX.to_le_bytes());
        let result = summarize_reader(&mut Cursor::new(&bytes), bytes.len() as u64).unwrap();
        assert_eq!(result.metadata_entries_scanned, 0);
        assert!(!result.metadata_scan_complete);
    }

    #[test]
    fn malicious_array_length_is_bounded_without_allocation() {
        let mut bytes = header(1);
        bytes.extend_from_slice(&("tokenizer.ggml.tokens".len() as u64).to_le_bytes());
        bytes.extend_from_slice(b"tokenizer.ggml.tokens");
        bytes.extend_from_slice(&9u32.to_le_bytes());
        bytes.extend_from_slice(&8u32.to_le_bytes());
        bytes.extend_from_slice(&u64::MAX.to_le_bytes());
        let result = summarize_reader(&mut Cursor::new(&bytes), bytes.len() as u64).unwrap();
        assert!(!result.metadata_scan_complete);
    }

    #[test]
    fn truncated_metadata_cannot_be_classified_complete() {
        let bytes = header(1);
        let result = summarize_reader(&mut Cursor::new(&bytes), bytes.len() as u64).unwrap();
        assert!(!result.metadata_scan_complete);
    }

    #[test]
    fn no_metadata_is_an_empty_complete_scan_not_a_model_validation() {
        let bytes = header(0);
        let result = summarize_reader(&mut Cursor::new(&bytes), bytes.len() as u64).unwrap();
        assert!(result.metadata_scan_complete);
        assert!(result.architecture.is_none());
        assert!(!result.header.contents_validated);
    }
}
