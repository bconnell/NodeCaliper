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
}

#[test]
fn bad_flags_do_not_succeed_or_reveal_paths() {
    let result = invoke(&["evaluate", "--model-file", "nodecaliper-nonexistent-model-file"]);
    assert!(!result.status.success());
    let stderr = String::from_utf8(result.stderr).unwrap();
    assert!(!stderr.contains("nodecaliper-nonexistent-model-file"));
    assert!(!stderr.contains("panic"));
    assert!(!invoke(&["inspect", "--not-a-real-option"]).status.success());
    assert!(!invoke(&["cpu-probe", "--iterations", "5000001"])
        .status
        .success());
}
