// SPDX-License-Identifier: MPL-2.0

use std::process::{Command, Output};

fn invoke(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_nodecaliper"))
        .args(args)
        .output()
        .expect("built NodeCaliper executable must launch")
}

#[test]
fn inspect_json_uses_a_versioned_and_bounded_schema() {
    let result = invoke(&["inspect", "--json"]);
    assert!(result.status.success());
    let stdout = String::from_utf8(result.stdout).unwrap();
    assert!(stdout.starts_with(r#"{"schema_version":1,"kind":"hardware_snapshot","#));
    assert!(stdout.trim_end().ends_with('}'));
    assert!(!stdout.contains("hostname"));
    assert!(!stdout.contains("home_directory"));
}

#[test]
fn inspect_json_includes_gpu_inventory_without_private_identifiers() {
    let result = invoke(&["inspect", "--json"]);
    assert!(result.status.success());
    let report: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    let inventory = report
        .get("gpu_inventory")
        .expect("hardware snapshot must include GPU inventory status");
    assert!(matches!(
        inventory.get("status").and_then(serde_json::Value::as_str),
        Some("complete" | "partial" | "unavailable")
    ));
    assert!(inventory
        .get("source")
        .and_then(serde_json::Value::as_str)
        .is_some());
    let adapters = inventory
        .get("adapters")
        .and_then(serde_json::Value::as_array)
        .expect("GPU inventory must contain an adapter array");
    for adapter in adapters {
        assert!(adapter.get("adapter_luid").is_none());
        assert!(adapter.get("pnp_instance_path").is_none());
        assert!(adapter.get("serial_number").is_none());
        if let Some(name) = adapter.get("name").and_then(serde_json::Value::as_str) {
            assert!(name.chars().count() <= 128);
            assert!(!name.chars().any(char::is_control));
        }
    }
    assert_eq!(report["claims"]["model_gpu_fit_verified"], false);
    assert_eq!(report["claims"]["runtime_gpu_allocation_measured"], false);
}

#[test]
fn evaluate_accepts_explicit_bytes_without_loading_a_model() {
    let result = invoke(&["evaluate", "--model-bytes", "1048576", "--json"]);
    assert!(result.status.success());
    let stdout = String::from_utf8(result.stdout).unwrap();
    assert!(stdout.contains(r#""required_bytes":1611661312"#));
    assert!(stdout.contains(r#""inference_verified":false"#));
    assert!(!stdout.contains(r#""status":"compatible""#));
}

#[test]
fn probe_is_actual_executable_work_and_not_inference() {
    let result = invoke(&["cpu-probe", "--iterations", "1000", "--json"]);
    assert!(result.status.success());
    let stdout = String::from_utf8(result.stdout).unwrap();
    assert!(stdout.contains(r#""iterations":1000"#));
    assert!(stdout.contains(r#""inference_benchmark":false"#));
    let probe: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    let checksum = probe["checksum"].as_u64().unwrap();
    assert_eq!(
        probe["checksum_hex"].as_str(),
        Some(format!("{checksum:016x}").as_str())
    );
}

#[test]
fn bad_flags_do_not_succeed_or_reveal_paths() {
    let result = invoke(&[
        "evaluate",
        "--model-file",
        "nodecaliper-nonexistent-model-file",
    ]);
    assert!(!result.status.success());
    let stderr = String::from_utf8(result.stderr).unwrap();
    assert!(!stderr.contains("nodecaliper-nonexistent-model-file"));
    assert!(!stderr.contains("panic"));
    assert!(!invoke(&["inspect", "--not-a-real-option"]).status.success());
    assert!(!invoke(&["cpu-probe", "--iterations", "5000001"])
        .status
        .success());
    assert!(
        !invoke(&["evaluate", "--model-bytes", "18446744073709551615"])
            .status
            .success()
    );
}

#[test]
fn model_header_reads_only_header_and_discloses_unverified_contents() {
    use std::fs::{self, OpenOptions};
    use std::io::Write;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock must be valid")
        .as_nanos();
    let unique = format!("model-header-{}-{timestamp}.gguf", std::process::id());
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(unique);
    let parent = path.parent().expect("fixture must have a target parent");
    fs::create_dir_all(parent).expect("test-owned build directory must be available");
    struct FixtureCleanup(PathBuf);
    impl Drop for FixtureCleanup {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }
    let cleanup_guard = FixtureCleanup(path.clone());
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&path)
        .expect("test fixture must be created within build-owned target directory");
    // A deliberately header-only fixture. It is not a valid complete model.
    let bytes = [
        71u8, 71, 85, 70, 3, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0,
    ];
    file.write_all(&bytes)
        .expect("test fixture write must succeed");
    drop(file);

    let selected = path.to_str().expect("fixture path must be Unicode");
    let result = invoke(&["model-header", "--file", selected, "--json"]);
    let cleanup = fs::remove_file(&path);
    assert!(cleanup.is_ok(), "test must clean up its own fixture");
    drop(cleanup_guard);
    assert!(result.status.success(), "header inspection failed");
    let stdout = String::from_utf8(result.stdout).unwrap();
    assert!(stdout.contains(r#""format":"gguf""#));
    assert!(stdout.contains(r#""format_version":3"#));
    assert!(stdout.contains(r#""contents_validated":false"#));
    assert!(
        !stdout.contains(selected),
        "file paths must never appear in reports"
    );
}

#[test]
fn model_summary_reports_only_approved_fields_with_incomplete_content_claim() {
    use std::fs::{self, OpenOptions};
    use std::io::Write;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock must be valid")
        .as_nanos();
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(format!("summary-{}-{timestamp}.gguf", std::process::id()));
    fs::create_dir_all(path.parent().expect("fixture directory"))
        .expect("test-owned target directory is writable");

    struct OwnedFixture(PathBuf);
    impl Drop for OwnedFixture {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }
    let cleanup = OwnedFixture(path.clone());

    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&path)
        .expect("fixture must be unique");
    let mut fixture = b"GGUF".to_vec();
    fixture.extend_from_slice(&3u32.to_le_bytes());
    fixture.extend_from_slice(&1u64.to_le_bytes());
    fixture.extend_from_slice(&2u64.to_le_bytes());
    for (key, val) in [
        ("general.name", "private model title"),
        ("general.architecture", "llama"),
    ] {
        fixture.extend_from_slice(&(key.len() as u64).to_le_bytes());
        fixture.extend_from_slice(key.as_bytes());
        fixture.extend_from_slice(&8u32.to_le_bytes());
        fixture.extend_from_slice(&(val.len() as u64).to_le_bytes());
        fixture.extend_from_slice(val.as_bytes());
    }
    file.write_all(&fixture).expect("fixture write");
    drop(file);

    let path_string = path.to_str().expect("fixture path is Unicode");
    let result = invoke(&["model-summary", "--file", path_string, "--json"]);
    let removed = fs::remove_file(&path);
    assert!(removed.is_ok(), "test must clean up its own fixture");
    assert!(result.status.success());
    let text = String::from_utf8(result.stdout).unwrap();
    assert!(text.contains(r#""architecture":"llama""#));
    assert!(text.contains(r#""metadata_entries_declared":2"#));
    assert!(text.contains(r#""metadata_entries_scanned":2"#));
    assert!(text.contains(r#""metadata_scan_complete":true"#));
    assert!(text.contains(r#""contents_validated":false"#));
    assert!(!text.contains("private model title"));
    assert!(!text.contains(path_string));
    drop(cleanup);
}

#[test]
fn model_summary_marks_truncated_skipped_values_incomplete() {
    use std::fs::{self, OpenOptions};
    use std::io::Write;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock must be valid")
        .as_nanos();
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(format!(
            "summary-truncated-{}-{timestamp}.gguf",
            std::process::id()
        ));
    fs::create_dir_all(path.parent().expect("fixture directory"))
        .expect("test-owned target directory is writable");

    struct OwnedFixture(PathBuf);
    impl Drop for OwnedFixture {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }
    let cleanup = OwnedFixture(path.clone());

    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&path)
        .expect("fixture must be unique");
    let mut fixture = b"GGUF".to_vec();
    fixture.extend_from_slice(&3u32.to_le_bytes());
    fixture.extend_from_slice(&1u64.to_le_bytes());
    fixture.extend_from_slice(&1u64.to_le_bytes());
    let key = "general.name";
    fixture.extend_from_slice(&(key.len() as u64).to_le_bytes());
    fixture.extend_from_slice(key.as_bytes());
    fixture.extend_from_slice(&8u32.to_le_bytes());
    fixture.extend_from_slice(&4u64.to_le_bytes());
    fixture.push(b'x'); // The remaining declared value bytes are absent.
    file.write_all(&fixture).expect("fixture write");
    drop(file);

    let path_string = path.to_str().expect("fixture path is Unicode");
    let result = invoke(&["model-summary", "--file", path_string, "--json"]);
    let removed = fs::remove_file(&path);
    assert!(removed.is_ok(), "test must clean up its own fixture");
    assert!(
        result.status.success(),
        "truncated metadata must be reported"
    );
    let text = String::from_utf8(result.stdout).unwrap();
    assert!(text.contains(r#""metadata_entries_declared":1"#));
    assert!(text.contains(r#""metadata_entries_scanned":0"#));
    assert!(text.contains(r#""metadata_scan_complete":false"#));
    assert!(text.contains(r#""contents_validated":false"#));
    assert!(!text.contains(path_string));
    drop(cleanup);
}

#[test]
fn model_header_rejects_an_unrecognized_regular_file() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml");
    let result = invoke(&["model-header", "--file", path, "--json"]);
    assert!(!result.status.success());
    let stderr = String::from_utf8(result.stderr).unwrap();
    assert!(
        !stderr.contains(path),
        "error must not reveal the selected path"
    );
    assert!(!stderr.contains("panic"), "invalid format should not panic");
}

#[test]
fn model_validate_checks_tensor_structure_without_reading_payload_or_leaking_names() {
    use std::fs::{self, OpenOptions};
    use std::io::Write;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock must be valid")
        .as_nanos();
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(format!("validate-{}-{timestamp}.gguf", std::process::id()));
    fs::create_dir_all(path.parent().expect("fixture directory"))
        .expect("test-owned target directory is writable");

    struct OwnedFixture(PathBuf);
    impl Drop for OwnedFixture {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }
    let cleanup = OwnedFixture(path.clone());

    fn append_string(data: &mut Vec<u8>, value: &str) {
        data.extend_from_slice(&(value.len() as u64).to_le_bytes());
        data.extend_from_slice(value.as_bytes());
    }

    let mut fixture = b"GGUF".to_vec();
    fixture.extend_from_slice(&3u32.to_le_bytes());
    fixture.extend_from_slice(&1u64.to_le_bytes()); // one tensor
    fixture.extend_from_slice(&2u64.to_le_bytes()); // two metadata entries
    for (key, value) in [
        ("general.architecture", "llama"),
        ("general.name", "private-model-title"),
    ] {
        append_string(&mut fixture, key);
        fixture.extend_from_slice(&8u32.to_le_bytes()); // string
        append_string(&mut fixture, value);
    }
    append_string(&mut fixture, "private.tensor.name");
    fixture.extend_from_slice(&1u32.to_le_bytes()); // one dimension
    fixture.extend_from_slice(&32u64.to_le_bytes()); // Q4_0 row size
    fixture.extend_from_slice(&2u32.to_le_bytes()); // GGML_TYPE_Q4_0
    fixture.extend_from_slice(&0u64.to_le_bytes()); // aligned data offset
    let tensor_data_start = fixture.len().div_ceil(32) * 32;
    fixture.resize(tensor_data_start, 0);
    fixture.extend_from_slice(&[0x5a; 18]); // Q4_0 block payload

    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&path)
        .expect("fixture must be unique");
    file.write_all(&fixture).expect("fixture write");
    drop(file);

    let path_string = path.to_str().expect("fixture path is Unicode");
    let result = invoke(&["model-validate", "--file", path_string, "--json"]);
    assert!(result.status.success(), "valid GGUF structure should pass");
    let report: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(report["schema_version"], 1);
    assert_eq!(report["kind"], "gguf_structure_validation");
    assert_eq!(report["metadata_entries_declared"], 2);
    assert_eq!(report["metadata_entries_scanned"], 2);
    assert_eq!(report["tensor_count_declared"], 1);
    assert_eq!(report["tensor_entries_scanned"], 1);
    assert_eq!(report["tensor_data_offset_bytes"], tensor_data_start);
    assert_eq!(report["structure_validated"], true);
    assert_eq!(report["tensor_payloads_read"], false);
    assert_eq!(report["contents_validated"], false);
    let text = String::from_utf8(result.stdout).unwrap();
    assert!(!text.contains("private-model-title"));
    assert!(!text.contains("private.tensor.name"));
    assert!(!text.contains(path_string));
    drop(cleanup);
}

#[test]
fn model_validate_rejects_invalid_utf8_metadata_without_leaking_values_or_paths() {
    use std::fs::{self, OpenOptions};
    use std::io::Write;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock must be valid")
        .as_nanos();
    let target = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target");
    fs::create_dir_all(&target).expect("test-owned target directory is writable");

    struct OwnedFixture(PathBuf);
    impl Drop for OwnedFixture {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    fn append_string(data: &mut Vec<u8>, value: &str) {
        data.extend_from_slice(&(value.len() as u64).to_le_bytes());
        data.extend_from_slice(value.as_bytes());
    }

    for (case, is_array, value) in [
        ("scalar", false, &b"private-scalar-\xff"[..]),
        ("array", true, &b"private-array-\xc0\xaf"[..]),
    ] {
        let path = target.join(format!(
            "validate-invalid-utf8-{case}-{}-{timestamp}.gguf",
            std::process::id()
        ));
        let cleanup = OwnedFixture(path.clone());

        let mut fixture = b"GGUF".to_vec();
        fixture.extend_from_slice(&3u32.to_le_bytes());
        fixture.extend_from_slice(&0u64.to_le_bytes()); // no tensors
        fixture.extend_from_slice(&1u64.to_le_bytes()); // one metadata entry
        append_string(&mut fixture, "example.value");
        if is_array {
            fixture.extend_from_slice(&9u32.to_le_bytes()); // array
            fixture.extend_from_slice(&8u32.to_le_bytes()); // string elements
            fixture.extend_from_slice(&1u64.to_le_bytes()); // one element
        } else {
            fixture.extend_from_slice(&8u32.to_le_bytes()); // string
        }
        fixture.extend_from_slice(&(value.len() as u64).to_le_bytes());
        fixture.extend_from_slice(value);
        fixture.resize(fixture.len().div_ceil(32) * 32, 0);

        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&path)
            .expect("fixture must be unique");
        file.write_all(&fixture).expect("fixture write");
        drop(file);

        let path_string = path.to_str().expect("fixture path is Unicode");
        let result = invoke(&["model-validate", "--file", path_string, "--json"]);
        assert_eq!(result.status.code(), Some(2));
        let diagnostics = format!(
            "{}{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
        assert!(diagnostics.contains("invalid GGUF metadata within validation limits"));
        assert!(!diagnostics.contains(path_string));
        assert!(!diagnostics.contains("private-scalar"));
        assert!(!diagnostics.contains("private-array"));
        drop(cleanup);
    }
}

#[test]
fn benchmark_failure_redacts_selected_paths_without_launching_a_model_runtime() {
    use std::fs::{self, OpenOptions};
    use std::io::Write;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock must be valid")
        .as_nanos();
    let model = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(format!("benchmark-redaction-{timestamp}.gguf"));
    fs::create_dir_all(model.parent().expect("fixture directory"))
        .expect("test-owned target directory must be available");
    struct FixtureCleanup(PathBuf);
    impl Drop for FixtureCleanup {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }
    let cleanup = FixtureCleanup(model.clone());
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&model)
        .expect("synthetic model fixture must be unique");
    let mut header = b"GGUF".to_vec();
    header.extend_from_slice(&3u32.to_le_bytes());
    header.extend_from_slice(&0u64.to_le_bytes());
    header.extend_from_slice(&0u64.to_le_bytes());
    file.write_all(&header)
        .expect("synthetic model header must be written");
    drop(file);

    let runtime = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let runtime_text = runtime.to_str().expect("test runtime path must be Unicode");
    let model_text = model.to_str().expect("test model path must be Unicode");
    let result = Command::new(env!("CARGO_BIN_EXE_nodecaliper"))
        .args([
            "benchmark",
            "--runtime",
            runtime_text,
            "--model-file",
            model_text,
            "--json",
        ])
        .output()
        .expect("NodeCaliper executable must launch");

    assert!(!result.status.success());
    let stderr = String::from_utf8(result.stderr).expect("diagnostic is UTF-8");
    assert!(!stderr.contains(runtime_text));
    assert!(!stderr.contains(model_text));
    assert!(!stderr.contains("panic"));
    drop(cleanup);
}
