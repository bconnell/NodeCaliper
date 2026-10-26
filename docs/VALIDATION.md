# Validation contract

The scripts/check.sh and scripts/check.ps1 files are executable local gates, not hosted CI configuration. They must fail decisively on formatting, lint, unit or integration failures, build failures, incorrect report shape, or an accepted unbounded probe request. The integration suite must also exercise bounded model-header recognition, privacy-limited metadata summary, truncated or oversized input and rejection of unsupported input.

Before invoking Cargo, both scripts require at least 1 GiB of free disk space, available memory and commit headroom, then limit Cargo to one build job. Windows additionally checks free virtual memory. Linux fails closed if `/proc/meminfo` is unavailable or lacks the `MemAvailable`, `CommitLimit` or `Committed_AS` counters. These preflights reduce avoidable pressure; they do not guarantee that every machine can finish a release build.

A model-summary report exposes both untrusted declared metadata count and actual scanned count, and never treats a completed prefix scan as full-model validation.

The Rust integration tests execute the compiled application and verify normal and adversarial CLI flows, including benchmark path redaction with a deliberately non-executable local file. GPU inventory tests cover bounded adapter counts and names, strict numeric parsing, oversized attributes, path containment, inconsistent driver counters, unknown-value semantics and DXGI structure conversion. Windows executable tests query the current DXGI inventory; Linux parser fixtures do not replace native Linux validation. Benchmark unit tests use synthetic local child processes to exercise the fixed argument vector, strict result parsing, memory preflight, output caps, nonzero exit, timeout, cancellation, environment-token removal and report redaction. They do not launch an inference runtime or model. The gates run Cargo tests with one test thread and one build job.

To claim a verified release, test the exact resulting source revision on real supported Linux and Windows machines. Inspect resource use on modest systems, not just a fast development workstation. Check real packaged release binaries, document compiler versions, and do not infer cross-platform performance from unit tests or cross-compilation alone.

## Windows GPU inventory candidate — 2026-10-25

- Exact candidate: `c102dfc42bb4b7cfcb9a295159b05e7bfdc5bb9c` (`feat: add bounded GPU inventory`). Environment: Windows 10 Home x64, Windows PowerShell 5.1.19041.6456, rustc 1.96.0 and Cargo 1.96.0.
- The native PowerShell 5.1 `scripts/check.ps1` gate passed on the clean candidate. Its pre-run snapshot was 1.53 GiB free physical RAM, 10.59 GiB free virtual memory, 10.59 GiB commit headroom and 74.62 GiB free disk. The gate ran formatting, warning-free Clippy, 75 unit tests, 10 CLI integration tests, 3 text-quality tests, release build, positive GGUF metadata/redaction smoke and three negative controls.
- The release executable is 493,568 bytes. A direct release `inspect --json` run returned one DXGI adapter, AMD Radeon(TM) Vega 6 Graphics. An independent Windows video-controller view matched its name and PCI identity. DXGI and WMI memory values are different source observations and are not treated as equal. This is one host observation, not broad low-end performance evidence or an application classification of integrated versus discrete graphics.
- Native Linux compilation and device comparison, a user-selected real runtime/model pair, runtime GPU allocation, held-out calibration, and broader low-end hardware measurements remain unverified.

Presently the tests do not prove:
* real runtime/model compatibility or inference performance; no real pair is executed by the current gate;
* complete GGUF model validation, tensor integrity, or metadata safety; a bounded metadata prefix scan is not full validation;
* OS network isolation or behavior of third-party runtimes;
* GPU scheduling, model fit, runtime allocation, or broad support across drivers and platforms;
* predictor accuracy;
* native Linux inventory/runtime behavior or inference performance on broader low-end systems.

Future backend integrations require permission boundaries, timeout, bounded output, process-tree ownership, cleanup after interrupted execution, and deliberate resource-pressure and malformed-input tests before any public claims.

## Integrated main and security review — 2026-10-25 local / 2026-10-26 UTC

- The exact integrated source candidate `39ed19cea19d00da26f5d4cd082639b83b2bc097` passed the native Windows PowerShell 5.1 `scripts/check.ps1` gate on Windows 10 Home x64 with PowerShell 5.1.19041.6456 and rustc/Cargo 1.96.0. The pre-run snapshot was 1.06 GiB free physical RAM, 10.57 GiB Windows commit headroom and 74.61 GiB free disk.
- That gate passed formatting, Clippy with warnings denied, 75 unit tests, 10 CLI integration tests, 3 text-quality tests, the release build, and positive synthetic GGUF metadata/redaction smoke coverage with three negative controls (invalid header, unsupported summary source, and excessive CPU iterations). It did not launch a real inference runtime or model.
- The later test-only commit `f3486f6a63471d1262a59bc25bcc4b7f3e109153` expanded the source-header assertions to `benchmark.rs`, `benchmark_process.rs` and `gpu_inventory.rs`. On that exact commit, `cargo test --test text_quality --locked --offline` passed all 3 tests, `cargo fmt --check` passed, and `git diff --check` passed. The full release wrapper has not been rerun on `f3486f6`.
- Whole-repository source security scan `dbaf5443-3433-4bf1-89c8-4b595bfdc0dd` completed with all 32 tracked files covered at exact revision `39ed19c`. It reports one medium CWE-250 finding: on Linux, the opt-in Unix launcher does not suppress privilege gains from set-user-ID, set-group-ID or file-capability metadata on a user-selected runtime. At the scanned revision, `SECURITY.md` described an account-permissions boundary. The source review was not native Linux execution, and no privileged fixture test was available. The current README and SECURITY.md now disclose the privilege-metadata behavior; the launcher still lacks a code mitigation and the Linux regression remains unverified.
- Native Linux build/runtime validation, real runtime/model acceptance, current dependency advisory/license database review, representative low-end/shared-GPU measurements, held-out calibration and privacy-observation verification remain unproven. The product remains early development.
