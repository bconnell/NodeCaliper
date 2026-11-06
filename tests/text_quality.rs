// SPDX-License-Identifier: MPL-2.0

use std::path::Path;

const README: &str = include_str!("../README.md");
const SECURITY: &str = include_str!("../SECURITY.md");
const LICENSE: &str = include_str!("../LICENSE");
const ARCHITECTURE: &str = include_str!("../docs/ARCHITECTURE.md");
const LINUX_CHECK: &str = include_str!("../scripts/check.sh");
const WINDOWS_CHECK: &str = include_str!("../scripts/check.ps1");

#[test]
fn public_copy_reports_real_maturity_and_limits() {
    for required in [
        "Current maturity: early development.",
        "does not load models",
        "does not verify model compatibility",
        "shared-system value is the maximum system memory the adapter may consume",
        "do not classify an adapter as integrated or discrete",
        "Ubuntu WSL2 using an ext4 worktree",
        "Bare-metal Linux validation",
        "Rust 1.74 itself has not been verified",
        "not a promise that the model will run",
        "PR_SET_NO_NEW_PRIVS",
        "the runtime does not start if the kernel cannot set this flag",
        "This prevents set-user-ID/set-group-ID bits and file capabilities from granting additional privileges through exec.",
        "The benchmark preflight does not pin the model file through launch",
    ] {
        assert!(
            README.contains(required),
            "README must preserve the qualification: {required}"
        );
    }
    assert!(SECURITY.contains("not implement a third-party privacy audit"));
    assert!(SECURITY.contains("256-byte cap"));
    assert!(SECURITY.contains("PnP instance paths and serial numbers are not reported"));
    assert!(SECURITY.contains(
        "model-validate command checks GGUF metadata encoding and tensor-table structure"
    ));
    assert!(SECURITY.contains("It does not read tensor payloads"));
    assert!(SECURITY.contains("PR_SET_NO_NEW_PRIVS"));
    assert!(SECURITY.contains("the runtime does not start if the kernel cannot set this flag"));
    assert!(SECURITY.contains("This prevents set-user-ID/set-group-ID bits and file capabilities from granting additional privileges through exec."));
    assert!(
        SECURITY.contains("NodeCaliper does not pin the model file between preflight and launch")
    );
    assert!(SECURITY.contains("would narrow the timing window but would not close it"));
    assert!(SECURITY.contains("does not claim race-free model pinning"));
    assert!(ARCHITECTURE.contains("not identical to actual runtime memory use"));
    assert!(ARCHITECTURE.contains("PR_SET_NO_NEW_PRIVS"));
    assert!(ARCHITECTURE.contains("failure to set the flag prevents launch"));
    assert!(README.contains("privacy verification design"));
    assert!(README.contains("model-summary"));
    assert!(README.contains("model-validate"));
    assert!(README.contains("incomplete status"));
    assert!(README.contains("contents") || README.contains("metadata"));
}

#[test]
fn license_and_source_headers_are_consistent() {
    assert!(LICENSE.starts_with("Mozilla Public License Version 2.0"));
    for (path, contents) in [
        ("src/main.rs", include_str!("../src/main.rs")),
        ("src/cli.rs", include_str!("../src/cli.rs")),
        ("src/hardware.rs", include_str!("../src/hardware.rs")),
        ("src/assessment.rs", include_str!("../src/assessment.rs")),
        ("src/probe.rs", include_str!("../src/probe.rs")),
        ("src/output.rs", include_str!("../src/output.rs")),
        ("src/model.rs", include_str!("../src/model.rs")),
        ("src/benchmark.rs", include_str!("../src/benchmark.rs")),
        (
            "src/benchmark_process.rs",
            include_str!("../src/benchmark_process.rs"),
        ),
        (
            "src/gpu_inventory.rs",
            include_str!("../src/gpu_inventory.rs"),
        ),
        (
            "src/model_metadata.rs",
            include_str!("../src/model_metadata.rs"),
        ),
        (
            "src/model_validate.rs",
            include_str!("../src/model_validate.rs"),
        ),
        (
            "tests/cli_integration.rs",
            include_str!("cli_integration.rs"),
        ),
    ] {
        assert!(
            contents.starts_with("// SPDX-License-Identifier: MPL-2.0"),
            "missing source license: {path}"
        );
    }
}

#[test]
fn public_document_links_have_local_targets() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for relative_path in [
        "LICENSE",
        "SECURITY.md",
        "CONTRIBUTING.md",
        "docs/ARCHITECTURE.md",
        "docs/ROADMAP.md",
        "docs/MODEL_FORMATS.md",
        "docs/RELEASE_ACCEPTANCE.md",
        "docs/VALIDATION.md",
        "docs/PRIVACY_VERIFICATION.md",
        "scripts/check.sh",
        "scripts/check.ps1",
    ] {
        assert!(
            root.join(relative_path).is_file(),
            "missing public documentation or local gate: {relative_path}"
        );
    }
}

#[test]
fn windows_gate_isolates_cargo_artifacts_from_other_source_trees() {
    let target_root = WINDOWS_CHECK
        .find("$targetDirectory = Join-Path $repoRoot 'target'")
        .expect("the Windows gate should keep build artifacts under the repository target");
    let gate_target = WINDOWS_CHECK
        .find("$checkTargetDirectory = Join-Path $targetDirectory 'check'")
        .expect("the Windows gate should own an isolated Cargo target directory");
    let target_override = WINDOWS_CHECK
        .find("$env:CARGO_TARGET_DIR = $checkTargetDirectory")
        .expect("the Windows gate should direct Cargo into its isolated target directory");
    let format_gate = WINDOWS_CHECK
        .find("& cargo fmt --all -- --check")
        .expect("the Windows gate should run the repository formatter");
    let release_executable = WINDOWS_CHECK
        .find("$exe = Join-Path $checkTargetDirectory 'release\\nodecaliper.exe'")
        .expect("the Windows gate should smoke the executable it built");

    assert!(target_root < gate_target);
    assert!(gate_target < target_override);
    assert!(target_override < format_gate);
    assert!(format_gate < release_executable);
    assert!(WINDOWS_CHECK.contains("$previousTargetDirectory = $env:CARGO_TARGET_DIR"));
    assert!(WINDOWS_CHECK.contains("Remove-Item Env:CARGO_TARGET_DIR"));
    assert!(WINDOWS_CHECK.contains("$env:CARGO_TARGET_DIR = $previousTargetDirectory"));
}

#[test]
fn linux_gate_isolates_cargo_artifacts_from_other_source_trees() {
    let target_root = LINUX_CHECK
        .find("target_directory=target")
        .expect("the Linux gate should keep build artifacts under the repository target");
    let target_guard = LINUX_CHECK
        .find("if [ -L \"$target_directory\" ] ||")
        .expect("the Linux gate should reject a symlink at its target root");
    let gate_target = LINUX_CHECK
        .find("check_target=\"$target_directory/check\"")
        .expect("the Linux gate should own an isolated Cargo target directory");
    let target_override = LINUX_CHECK
        .find("export CARGO_TARGET_DIR=\"$check_target\"")
        .expect("the Linux gate should direct Cargo into its isolated target directory");
    let format_gate = LINUX_CHECK
        .find("cargo fmt --all -- --check")
        .expect("the Linux gate should run the repository formatter");
    let release_executable = LINUX_CHECK
        .find("bin=\"$check_target/release/nodecaliper\"")
        .expect("the Linux gate should smoke the executable it built");
    let fixture_target = LINUX_CHECK
        .find("target = Path(os.environ[\"CARGO_TARGET_DIR\"])")
        .expect("the Linux gate should keep generated fixtures in its isolated target");

    assert!(target_root < gate_target);
    assert!(target_guard < gate_target);
    assert!(gate_target < target_override);
    assert!(target_override < format_gate);
    assert!(format_gate < release_executable);
    assert!(release_executable < fixture_target);
    assert!(!LINUX_CHECK.contains("bin=\"./target/release/nodecaliper\""));
}
