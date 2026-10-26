# Roadmap

These items describe current and planned development; inline status notes identify implemented work and its remaining acceptance gaps.

## Foundation
* Native, dependency-light Rust CLI
* Read-only hardware inspection and explicit unknown data
* Overflow-safe physical-memory budget estimation
* Bounded CPU diagnostic and versioned JSON
* Read-only GGUF v2/v3 header identification with explicitly unvalidated contents
* Bounded, partial-aware architecture and file-type metadata discovery
* Local source, test and release-build checks

## Measured capability assessment
* Bounded GGUF metadata and tensor-table structural validation, including fixed-buffer UTF-8 validation of metadata string values, is implemented on local candidate `d9d2cc4`; strict compatibility checking, other model formats and independently measured memory forecasting remain unimplemented
* Dedicated OS adapters with Windows-native and WSL2 Linux test evidence; a native Linux host remains required
* Repeatable reports with precise units, explicit uncertainty and provenance
* Model/runtime-specific memory estimates calibrated against real workloads
* Bounded GPU adapter inventory and source-qualified shared-memory observations are implemented on `main`; native Windows inventory and identity comparison are verified. The full WSL2 wrapper last passed on older candidate `84ab9aa0cbebbcaf211b92e347e96449b2907a3c`; code candidate `948ecadaa2e1e63005474a19c1c3f206acbab37b` has Bash syntax evidence only because this WSL distribution lacks Cargo and rustc. Native Linux host validation and broader low-end hardware evidence remain.

## Controlled inference measurements
* Implemented candidate: opt-in local `llama-bench` process with bounded arguments/output/time, cancellation, process cleanup, and redacted reports. Its JSON parser checks average durations and throughput summaries against the run samples using tolerances aligned with the emitted precision, and derives nanosecond standard deviation from the raw samples. The producer's unsigned-integer deviation is checked only when its intermediate arithmetic is safe.
* The most recent full native Windows wrapper pass is recorded on exact clean documentation candidate `c5968e5b6b4a74cf451f96e02e8325ca03bf2b1d`: 94 unit tests, 12 CLI integration tests, 5 text-quality tests, formatting, Clippy with warnings denied, release build, synthetic GGUF summary/redaction and tensor-structure smoke, and four negative controls. The latest compiled source package was verified and installed from its extracted archive on exact candidate `a5beb0e074b29dd0800fdb9da75bab2d7a773c7b`; this is not a signed installer or broad distribution claim. See [VALIDATION.md](VALIDATION.md) for exact results. The WSL2 wrapper's last full pass remains on older candidate `84ab9aa0cbebbcaf211b92e347e96449b2907a3c`; the current Linux script has Windows-hosted Bash syntax evidence only. Real runtime/model acceptance is still required before calling the inference path validated; current process tests use synthetic local child processes. Native Linux host validation remains open.
* The later UTF-8 metadata-string follow-up on local candidate `d9d2cc4` passed direct serial all-target tests, formatting, Clippy, release build, and synthetic executable smoke checks. Windows PowerShell 5.1.19041.6456 parsed `scripts/check.ps1` with zero errors. On documentation candidate `1e0568d`, the wrapper stopped before Cargo at its 1 GiB physical-RAM preflight (656 MiB available); see [VALIDATION.md](VALIDATION.md).
* Test-only commit `04ca773` adds executable CLI coverage that malformed UTF-8 in scalar and array metadata is rejected without exposing its value or the selected path. The exact tree passed serial all-target tests (90 unit, 12 CLI integration, 3 text-quality), Clippy, formatting, and whitespace checks; the full wrapper was not run because free physical RAM was 724 MiB. See [VALIDATION.md](VALIDATION.md).
* The exact-current PowerShell wrapper attempt on `216e7cb` stopped at its 1 GiB physical-RAM preflight with 636 MiB available, before Cargo, release build, or smoke. The wrapper sets one Cargo job and one test thread; this is a blocked preflight, not a gate pass. See [VALIDATION.md](VALIDATION.md).
* Refreshed exact-current source packaging passed on candidate `92266f6`: 78 archive entries, all 41 third-party license files, the new CLI regression, and a matching embedded VCS SHA. Cargo used `--no-verify`, so this proves archive contents only, not compilation or installation. See [VALIDATION.md](VALIDATION.md).
* Exact-current candidate `7d22d25` source archive verification and offline installation passed. The installed executable passed version, `inspect`, `evaluate`, and malformed-UTF-8 scalar/array redaction smokes. This is local package proof, not signed or broad distribution; see [VALIDATION.md](VALIDATION.md).
* Runtime-specific startup latency, application compatibility and predictor calibration remain unverified.
* Adapter capacity and AMDGPU driver-wide memory counters are observations only. Runtime-specific GPU allocation, model fit, integrated/discrete classification and inference calibration remain unverified.

## Privacy verification (not yet implemented)
* Clearly defined adversary and at-risk user requirements before claiming protection
* Explicit opt-in for owned-process network activity observations
* Bounded, privacy-safe destination summaries; no traffic payload or private document collection
* Negative controls and tests covering inaccessible network data, partial visibility, cancellation and cleanup
* Reproducible findings with recorded scope, privilege limits and uncertainty; never an absolute privacy guarantee

## Public usefulness
* Compare reproducible measurements across hardware classes without exposing private machine data
* Publish validation methodology and opt-in, consented sample data
* Evaluate prediction quality on held-out machines and abstain from unreliable predictions
* Release practical guides for modest systems and offline operation

A capability is marked complete only after both implementation and relevant native executable validation exist.

## Latest verification — 2026-10-26

- Exact source candidate `6b25cad0f0fa377cbbd1ebe4631b7a9a7bfe6419` passed serial offline tests (94 unit, 12 CLI integration, 4 text-quality), Clippy with warnings denied, formatting, whitespace checks, and an isolated release build. Windows PowerShell 5.1 version/inspect/synthetic-estimate/CPU-probe smoke passed with inference and GPU claims still false. Exact commands, executable hashes, and resource readings are in [VALIDATION.md](VALIDATION.md).
- `cargo package` compiled and verified the exact candidate; all 78 archive files, 41 third-party license files, and embedded VCS SHA were checked. Installing from the extracted archive and running the installed CLI smoke, global help, and a path-redacted missing-runtime negative control passed. The control exited 2 and launched no runtime. This is source-package/local-install proof, not signed or broad distribution.
- On prior documentation candidate `7f093cc`, the Windows wrapper stopped at its 1 GiB RAM preflight (595.8 MiB). The native Windows PowerShell 5.1 wrapper subsequently passed on exact clean documentation candidate `c5968e5`, with 94 unit, 12 CLI integration, 5 text-quality tests, Clippy, formatting, release build, synthetic GGUF smoke, and four negative controls. This does not establish native Linux validation; exact evidence is in [VALIDATION.md](VALIDATION.md).
- No local runtime/model path was supplied, so real inference remains untested. Native Linux, low-end/shared-GPU fit, held-out calibration, field-informed privacy monitoring, formal security-scan preflight, and signed/broad release acceptance remain open.
- Local `main` candidate `bb54fcf` now isolates the Linux check script's Cargo outputs, release smoke binary, and generated fixture under `target/check`. Its direct Windows-hosted tests passed (94 unit, 12 CLI integration, 5 text-quality), formatting, Clippy, release build, executable smoke, and four negative controls. The Windows-hosted Git Bash syntax check is not Linux execution.
- The Windows PowerShell 5.1 wrapper later passed on exact clean documentation-only descendant `c5968e5`; no Linux runtime gate was run.
- Exact source candidate `a5beb0e` passed `cargo package` verification and installation from the extracted archive. The archive has 78 entries, all 41 third-party license files, `THIRD-PARTY-NOTICES.md`, core policy files, and a matching embedded source SHA. The installed binary passed version/help/inspect/evaluate/CPU-probe smoke with unverified inference and GPU claims preserved. This is not signed or broad distribution; see [VALIDATION.md](VALIDATION.md).
- Native Linux execution, real runtime/model measurement, representative low-end/shared-GPU fit, held-out calibration, field-informed privacy observation, formal security review, and signed/broad release readiness remain open.
