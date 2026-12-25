// SPDX-License-Identifier: MPL-2.0

use std::io::Read;
use std::path::Path;

#[cfg(windows)]
const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
#[cfg(windows)]
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;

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

pub(crate) fn open_regular_model_file(
    path: &Path,
    open_error: &'static str,
    metadata_error: &'static str,
    non_regular_error: &'static str,
) -> Result<(std::fs::File, std::fs::Metadata), &'static str> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // A checked pathname can become a FIFO before open; avoid blocking while
        // resolving it and refuse a final-component symlink replacement.
        options.custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Open the final reparse point itself so its handle can be rejected
        // without following a pathname replacement to another object.
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }

    let file = options.open(path).map_err(|_| open_error)?;
    let metadata = file.metadata().map_err(|_| metadata_error)?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(non_regular_error);
        }
    }
    if !metadata.is_file() {
        return Err(non_regular_error);
    }
    Ok((file, metadata))
}

pub fn inspect_file(path: &Path) -> Result<ModelHeader, &'static str> {
    inspect_file_snapshot(path).map(|(header, _)| header)
}

pub(crate) fn inspect_file_snapshot(
    path: &Path,
) -> Result<(ModelHeader, std::fs::Metadata), &'static str> {
    // Reject links and non-files before opening so a user's explicit file selection
    // cannot accidentally refer to a device, pipe, directory or alternate path.
    let selected =
        std::fs::symlink_metadata(path).map_err(|_| "selected model file cannot be inspected")?;
    if !selected.file_type().is_file() {
        return Err("selected model path must be a regular file, not a link or device");
    }
    if selected.len() < HEADER_BYTES as u64 {
        return Err("model file is too short for a GGUF header");
    }

    let (mut file, current) = open_regular_model_file(
        path,
        "selected model file cannot be opened",
        "selected model metadata cannot be read",
        "selected model file changed or has an invalid length",
    )?;
    if current.len() < HEADER_BYTES as u64 {
        return Err("selected model file changed or has an invalid length");
    }

    // Exactly one bounded read. File contents and file paths are never emitted.
    let mut header = [0u8; HEADER_BYTES];
    file.read_exact(&mut header)
        .map_err(|_| "model header read failed or file changed")?;
    let parsed = parse_gguf_header(&header)?;
    let after = file
        .metadata()
        .map_err(|_| "selected model metadata cannot be read")?;
    if current.len() != after.len() || current.modified().ok() != after.modified().ok() {
        return Err("selected model file changed during header inspection");
    }
    Ok((parsed, after))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    struct RemoveOnDrop {
        path: std::path::PathBuf,
        remove_parent_directory: bool,
    }

    impl Drop for RemoveOnDrop {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.path);
            if let Some(parent) = self.path.parent().filter(|_| self.remove_parent_directory) {
                let _ = std::fs::remove_dir(parent);
            }
        }
    }

    #[cfg(unix)]
    struct ChildGuard(std::process::Child);

    #[cfg(unix)]
    impl Drop for ChildGuard {
        fn drop(&mut self) {
            match self.0.try_wait() {
                Ok(Some(_)) => {}
                Ok(None) | Err(_) => {
                    let _ = self.0.kill();
                    let _ = self.0.wait();
                }
            }
        }
    }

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

    #[test]
    fn safe_model_open_keeps_regular_file_contents_readable() {
        use std::time::{SystemTime, UNIX_EPOCH};

        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let mut path = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf();
        path.push(format!(
            "nodecaliper-open-{}-{unique}.gguf",
            std::process::id()
        ));
        let mut created = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .unwrap();
        let _cleanup = RemoveOnDrop {
            path: path.clone(),
            remove_parent_directory: false,
        };
        created.write_all(b"regular model file").unwrap();
        drop(created);

        let (mut opened, _) = open_regular_model_file(
            &path,
            "open failed",
            "metadata failed",
            "not a regular file",
        )
        .unwrap();
        let mut contents = Vec::new();
        opened.read_to_end(&mut contents).unwrap();

        assert_eq!(contents, b"regular model file");
    }

    #[cfg(windows)]
    #[test]
    fn safe_model_open_rejects_a_final_component_reparse_point() {
        use std::os::windows::fs::symlink_file;
        use std::time::{SystemTime, UNIX_EPOCH};

        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let mut target_path = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf();
        let prefix = format!("nodecaliper-reparse-{}-{unique}", std::process::id());
        target_path.push(format!("{prefix}-target.gguf"));
        let mut link_path = target_path.clone();
        link_path.set_file_name(format!("{prefix}-link.gguf"));

        let mut target = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target_path)
            .unwrap();
        let _target_cleanup = RemoveOnDrop {
            path: target_path.clone(),
            remove_parent_directory: false,
        };
        target.write_all(b"regular model file").unwrap();
        drop(target);

        const ERROR_PRIVILEGE_NOT_HELD: i32 = 1314;
        if let Err(error) = symlink_file(&target_path, &link_path) {
            if error.raw_os_error() == Some(ERROR_PRIVILEGE_NOT_HELD)
                && std::env::var_os("NODECALIPER_REQUIRE_WINDOWS_SYMLINK_TEST").is_none()
            {
                eprintln!(
                    "reparse-point assertion not exercised: symlink privilege is unavailable"
                );
                return;
            }

            panic!("failed to create the reparse-point regression symlink: {error}");
        }
        let _link_cleanup = RemoveOnDrop {
            path: link_path.clone(),
            remove_parent_directory: false,
        };

        let result = open_regular_model_file(
            &link_path,
            "open failed",
            "metadata failed",
            "not a regular file",
        );
        assert_eq!(result.err(), Some("not a regular file"));
    }

    #[cfg(unix)]
    #[test]
    fn fifo_open_is_nonblocking_before_regular_file_validation() {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;
        use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

        const FIFO_PATH: &str = "NODECALIPER_FIFO_PATH";
        if let Some(path) = std::env::var_os(FIFO_PATH) {
            let result = open_regular_model_file(
                Path::new(&path),
                "open failed",
                "metadata failed",
                "not a regular file",
            );
            assert!(result.is_err());
            return;
        }

        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let mut directory = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf();
        directory.push(format!("nodecaliper-fifo-{}-{unique}", std::process::id()));
        std::fs::create_dir(&directory).unwrap();
        let fifo = directory.join("model.gguf");
        let _cleanup = RemoveOnDrop {
            path: fifo.clone(),
            remove_parent_directory: true,
        };
        let encoded = CString::new(fifo.as_os_str().as_bytes()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(encoded.as_ptr(), 0o600) }, 0);

        let executable = std::env::current_exe().unwrap();
        let mut child = ChildGuard(
            std::process::Command::new(executable)
                .arg("--exact")
                .arg("model::tests::fifo_open_is_nonblocking_before_regular_file_validation")
                .arg("--nocapture")
                .env(FIFO_PATH, &fifo)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .unwrap(),
        );
        let deadline = Instant::now() + Duration::from_secs(2);
        let result = loop {
            if let Some(status) = child.0.try_wait().unwrap() {
                break status.success();
            }
            if Instant::now() >= deadline {
                if let Some(status) = child.0.try_wait().unwrap() {
                    break status.success();
                }
                let _ = child.0.kill();
                let _ = child.0.wait();
                break false;
            }
            std::thread::sleep(Duration::from_millis(10));
        };

        assert!(
            result,
            "opening a FIFO blocked or failed to reject its handle"
        );
    }
}
