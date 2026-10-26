# Validation contract

The scripts/check.sh and scripts/check.ps1 files are executable local gates, not hosted CI configuration. They must fail decisively on formatting, lint, unit or integration failures, build failures, incorrect report shape, or an accepted unbounded probe request. The integration suite must also exercise bounded model-header recognition, privacy-limited metadata summary, truncated or oversized input and rejection of unsupported input.

Before invoking Cargo, both scripts require at least 1 GiB of free disk space, available memory and commit headroom, then limit Cargo to one build job. Windows additionally checks free virtual memory. Linux fails closed if `/proc/meminfo` is unavailable or lacks the `MemAvailable`, `CommitLimit` or `Committed_AS` counters. These preflights reduce avoidable pressure; they do not guarantee that every machine can finish a release build.

A model-summary report exposes both untrusted declared metadata count and actual scanned count, and never treats a completed prefix scan as full-model validation.

The Rust integration tests execute the compiled application and verify normal and adversarial CLI flows, including benchmark path redaction with a deliberately non-executable local file. GPU inventory tests cover bounded adapter counts and names, strict numeric parsing, oversized attributes, path containment, inconsistent driver counters, unknown-value semantics and DXGI structure conversion. Windows executable tests query the current DXGI inventory; Linux parser fixtures do not replace native Linux validation. Benchmark unit tests use synthetic local child processes to exercise the fixed argument vector, strict result parsing, memory preflight, output caps, nonzero exit, timeout, cancellation, environment-token removal and report redaction. They do not launch an inference runtime or model. The gates run Cargo tests with one test thread and one build job.

To claim a verified release, test the exact resulting source revision on real supported Linux and Windows machines. Inspect resource use on modest systems, not just a fast development workstation. Check real packaged release binaries, document compiler versions, and do not infer cross-platform performance from unit tests or cross-compilation alone.

Presently the tests do not prove:
* real runtime/model compatibility or inference performance; no real pair is executed by the current gate;
* complete GGUF model validation, tensor integrity, or metadata safety; a bounded metadata prefix scan is not full validation;
* OS network isolation or behavior of third-party runtimes;
* GPU recognition and scheduling;
* predictor accuracy;
* Windows or Linux runtime execution unless a native test result is recorded.

Future backend integrations require permission boundaries, timeout, bounded output, process-tree ownership, cleanup after interrupted execution, and deliberate resource-pressure and malformed-input tests before any public claims.
