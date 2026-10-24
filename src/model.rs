// SPDX-License-Identifier: MPL-2.0

use std::io::Read;
use std::path::Path;

const HEADER_BYTES: usize = 24;
const GGUF_MAGIC: &[u8; 4] = b"GGUF";

#[derive(Debug, PartialEq, Eq)]
pub struct ModelHeader {
    pub format: &'static str,
    pub version: u32,
    pub tensor_count: u64,
    pub metadata_entry_count: u64,
    pub parsed_header_bytes: usize,
    pub contents_validated: bool,
}

pub fn parse_gguf_header(input: &[u8]) -> Result<ModelHeader, &'static str> {
    if input.len() < HEADER_BYTES {
        return Err("model file is too short for a GGUF header");
    }
    if &input[0..4] != GGUF_MAGIC {
        return Err("unsupported model header; this release only recognizes little-endian GGUF");
    }
    let version = u32::from_le_bytes(input[4..8].try_into().map_err(|_| "invalid GGUF version")?);
    if version != 2 && version != 3 {
        return Err("unsupported GGUF version");
    }

    let tensor_count = u64::from_le_bytes(
        input[8..16]
            .try_into()
            .map_err(|_| "invalid GGUF tensor count")?,
    );
    let metadata_entry_count = u64::from_le_bytes(
        input[16..24]
            .try_into()
            .map_err(|_| "invalid GGUF metadata count")?,
    );

    Ok(ModelHeader {
        format: "gguf",
        version,
        tensor_count,
        metadata_entry_count,
        parsed_header_bytes: HEADER_BYTES,
        contents_validated: false,
    })
}

pub fn inspect_file(path: &Path) -> Result<ModelHeader, &'static str> {
    // Reject links and non-files before opening so a user's explicit file selection
    // cannot accidentally refer to a device, pipe, directory or alternate path.
    let selected = std::fs::symlink_metadata(path)
        .map_err(|_| "selected model file cannot be inspected")?;
    if !selected.file_type().is_file() {
        return Err("selected model path must be a regular file, not a link or device");
    }
    if selected.len() < HEADER_BYTES as u64 {
        return Err("model file is too short for a GGUF header");
    }

    let mut file = std::fs::File::open(path)
        .map_err(|_| "selected model file cannot be opened")?;
    let current = file.metadata()
        .map_err(|_| "selected model metadata cannot be read")?;
    if !current.is_file() || current.len() < HEADER_BYTES as u64 {
        return Err("selected model file changed or has an invalid length");
    }

    // Exactly one bounded read. File contents and file paths are never emitted.
    let mut header = [0u8; HEADER_BYTES];
    file.read_exact(&mut header)
        .map_err(|_| "model header read failed or file changed")?;
    parse_gguf_header(&header)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(version: u32, tensor_count: u64, metadata_count: u64) -> [u8; HEADER_BYTES] {
        let mut data = [0u8; HEADER_BYTES];
        data[0..4].copy_from_slice(GGUF_MAGIC);
        data[4..8].copy_from_slice(&version.to_le_bytes());
        data[8..16].copy_from_slice(&tensor_count.to_le_bytes());
        data[16..24].copy_from_slice(&metadata_count.to_le_bytes());
        data
    }

    #[test]
    fn parses_both_supported_header_versions() {
        for version in [2, 3] {
            let parsed = parse_gguf_header(&header(version, 4, 19)).unwrap();
            assert_eq!(parsed.format, "gguf");
            assert_eq!(parsed.version, version);
            assert_eq!(parsed.tensor_count, 4);
            assert_eq!(parsed.metadata_entry_count, 19);
            assert_eq!(parsed.parsed_header_bytes, 24);
            assert!(!parsed.contents_validated);
        }
    }

    #[test]
    fn does_not_accept_truncation_or_unknown_format() {
        let original = header(3, 5, 7);
        for length in 0..HEADER_BYTES {
            assert!(parse_gguf_header(&original[..length]).is_err());
        }
        let mut invalid = original;
        invalid[0..4].copy_from_slice(b"NOPE");
        assert!(parse_gguf_header(&invalid).is_err());
    }

    #[test]
    fn rejects_unsupported_version_without_guessing() {
        for version in [0, 1, 4, u32::MAX] {
            assert!(parse_gguf_header(&header(version, 3, 2)).is_err());
        }
    }

    #[test]
    fn arbitrary_short_and_unknown_headers_never_panic() {
        for length in 0..=64 {
            let data = vec![0xa5_u8; length];
            assert!(parse_gguf_header(&data).is_err());
        }
    }

    #[test]
    fn preserves_counts_without_claiming_validation() {
        let result = parse_gguf_header(&header(3, u64::MAX, u64::MAX)).unwrap();
        assert_eq!(result.tensor_count, u64::MAX);
        assert_eq!(result.metadata_entry_count, u64::MAX);
        assert!(!result.contents_validated);
    }
}
