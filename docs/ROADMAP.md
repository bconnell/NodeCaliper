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
* Bounded GGUF metadata and tensor-table structural validation, including fixed-buffer UTF-8 validation of metadata string values, is implemented on local candidate `d9d2cc4`. A user-selected local GGUF v2 file also passed bounded structural validation on the installed Windows package from `6ca0d5b` (19 metadata entries and 291 tensor entries checked; payloads not read). Strict compatibility checking, other model formats and independently measured memory forecasting remain unimplemented.
* Dedicated OS adapters with Windows-native and WSL2 Linux test evidence; a native Linux host remains required
* Repeatable reports with precise units, explicit uncertainty and provenance
* Model/runtime-specific memory estimates calibrated against real workloads
* Bounded GPU adapter inventory and source-qualified shared-memory observations are implemented on `main`; native Windows inventory and identity comparison are verified. The Linux command-line gate has passed in Ubuntu WSL2 on ext4; bare-metal Linux hardware validation and broader low-end evidence remain. See the exact-candidate evidence below.

## Controlled inference measurements
* Implemented candidate: opt-in local `llama-bench` process with bounded arguments/output/time, cancellation, process cleanup, and redacted reports. Its JSON parser checks average durations and throughput summaries against the run samples using tolerances aligned with the emitted precision, and derives nanosecond standard deviation from the raw samples. The producer's unsigned-integer deviation is checked only when its intermediate arithmetic is safe.
* Exact current Windows and Linux gates, package/install evidence, remaining runtime limitations, and their candidate hashes are recorded under [Latest verification — 2026-11-06](#latest-verification--2026-11-06) and in [VALIDATION.md](VALIDATION.md). These local checks are not signed or broad-distribution proof.
* The later UTF-8 metadata-string follow-up on local candidate `d9d2cc4` passed direct serial all-target tests, formatting, Clippy, release build, and synthetic executable smoke checks. Windows PowerShell 5.1.19041.6456 parsed `scripts/check.ps1` with zero errors. On documentation candidate `1e0568d`, the wrapper stopped before Cargo at its 1 GiB physical-RAM preflight (656 MiB available); see [VALIDATION.md](VALIDATION.md).
* Test-only commit `04ca773` adds executable CLI coverage that malformed UTF-8 in scalar and array metadata is rejected without exposing its value or the selected path. The exact tree passed serial all-target tests (90 unit, 12 CLI integration, 3 text-quality), Clippy, formatting, and whitespace checks; the full wrapper was not run because free physical RAM was 724 MiB. See [VALIDATION.md](VALIDATION.md).
* The exact-current PowerShell wrapper attempt on `216e7cb` stopped at its 1 GiB physical-RAM preflight with 636 MiB available, before Cargo, release build, or smoke. The wrapper sets one Cargo job and one test thread; this is a blocked preflight, not a gate pass. See [VALIDATION.md](VALIDATION.md).
* Refreshed exact-current source packaging passed on candidate `92266f6`: 78 archive entries, all 41 third-party license files, the new CLI regression, and a matching embedded VCS SHA. Cargo used `--no-verify`, so this proves archive contents only, not compilation or installation. See [VALIDATION.md](VALIDATION.md).
* Exact-current candidate `7d22d25` source archive verification and offline installation passed. The installed executable passed version, `inspect`, `evaluate`, and malformed-UTF-8 scalar/array redaction smokes. This is local package proof, not signed or broad distribution; see [VALIDATION.md](VALIDATION.md).
* Runtime-specific startup latency, application compatibility and predictor calibration remain unverified.
* Adapter capacity and AMDGPU driver-wide memory counters are observations only. Runtime-specific GPU allocation, model fit, integrated/discrete classification and inference calibration remain unverified.

## Local-first calibration (not yet implemented)

Calibration will use only benchmark reports that the user explicitly selects on their own machine. There will be no cloud service, account, telemetry, automatic collection, or silent report upload. Imported reports must be validated for schema version, measurement units, NodeCaliper/runtime versions, model characteristics, and hardware provenance; source reports remain under the user's control and are never modified or disclosed by calibration.

Calibration samples and held-out evaluation samples must be selected and tracked separately. Results must show the observed prediction errors, sample counts, uncertainty, and the hardware/runtime scope. Duplicate or overlapping samples must not appear in both sets. With insufficient evidence, the result is `not calibrated` or `insufficient evidence`; the tool must not invent accuracy or claim generalization across hardware classes that have not been measured. Future high-end and multi-GPU classes may be represented in the schema, but are not presumed compatible. Multi-host contributions remain a future, explicitly consented capability requiring privacy review and independent validation.

The current schema-v1 benchmark report records model file size, runtime build identifiers, request settings, measurements, memory preflight values, and GPU inventory. It does not record a NodeCaliper release version, sufficient sanitized model characteristics, or a full OS/CPU/total-memory hardware summary. Those provenance fields and their validation must be implemented before imported reports can support calibration across hardware classes.

This workflow is not implemented and no prediction is calibrated today. The immediate product priority remains verified Windows/Linux support and real, controlled runtime acceptance; calibration must not delay that cross-platform deliverable.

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

## Verification history through 2026-10-26

- Source commit `1d7ede6b06bea6776fbd05f480a72a4819c2523d` raises the bounded metadata summary's string-array item cap to support common 32,000-item tokenizer arrays. The 1 MiB total scan cap, 128-entry cap, and fixed 8 KiB skip buffer remain unchanged; tests keep arrays above 65,536 items partial.
- That exact clean candidate passed Windows PowerShell 5.1 `scripts/check.ps1`: formatting, warning-free Clippy, 96 unit + 12 CLI integration + 5 text-quality tests, release build, GGUF summary and structure smokes, and four negative controls. It used one Cargo job and one test thread. See [VALIDATION.md](VALIDATION.md) for exact evidence and hashes.
- The exact-candidate release executable scanned all 19 metadata entries (723,757 bytes) in the user-selected GGUF and marked the summary complete; structural validation scanned all 291 tensor-table entries. Payloads and model contents remained unvalidated. A metadata-only estimate reported 8,771,702,496 required bytes against 1,214,906,368 available bytes, so no benchmark was launched.
- Exact documentation candidate `453d506236372790da7352f1affd9aace0078fab` passed offline package verification, all 113 extracted-source tests, and installation. The 78-file archive's embedded VCS SHA matched; all 41 license/notice files were present. The installed executable also passed bounded summary and structure checks against the selected GGUF.
- Earlier host inspection observed one AMD Radeon Vega 6 integrated adapter with DXGI dedicated-video capacity and shared-system maximum. These are adapter-capacity observations from one host, not runtime allocation, broad low-end coverage, or model-fit proof.
- WSL2 previously validated the Linux `PR_SET_NO_NEW_PRIVS` benchmark-child path; this is not bare-metal Linux evidence, and the full Linux wrapper has not run on the current candidate.
- Local `main` is the active integration branch; no push was performed. The last live remote-main observation remains `4e8c02e106bbbf9e3c41b2cb3c985469d8fba97a` and should be refreshed before any publication decision.
- No `llama-bench.exe` was found in the known Ollama installation tree; `llama-server.exe` was not treated as interchangeable. Real inference remains untested. Native Linux execution, representative low-end/integrated/shared-GPU fit, held-out calibration, field-informed privacy requirements, formal whole-source security review, and signed/broad release acceptance remain open.

## Latest verification — 2026-11-06

- Exact documentation candidate `18c01201d7271ff27e5564c27ae9e04bc26d9289` is clean on local `main` and passed the native Windows PowerShell 5.1 `scripts/check.ps1` gate with formatting, Clippy warnings denied, 97 unit tests, 12 CLI integration tests, 5 text-quality tests, release build, positive synthetic GGUF smokes, and four negative controls. It also passed exact-candidate package verification, 114 extracted-package tests, and offline installation; see [VALIDATION.md](VALIDATION.md). The gate used one Cargo job and one test thread.
- Candidate `b76fc2c17841c6aba755b10639fb47b7a42587b9` passed the full Linux `scripts/check.sh` gate in Ubuntu WSL2 from a temporary ext4 worktree: formatting, Clippy, 95 unit tests, 12 CLI integration tests, 5 text-quality tests, release build, positive GGUF smokes, negative controls, and the Unix FIFO opener regression. Windows product sources, scripts, and manifests are unchanged from the Windows-gated candidate `18c0120`; the full Windows gate and package/install checks have not been rerun on `b76fc2c`.
- This is Linux user-space evidence under WSL2, not independent bare-metal Linux hardware evidence. WSL's default UID 1000 has no passwd entry; validation used the existing root account and process-scoped Git ownership/line-ending settings. No WSL account, global Git setting, or system configuration was changed. The `/mnt/c` FIFO limitation was avoided by running the test on ext4.
- No real inference run was made; the known Ollama installation has no `llama-bench.exe`, and the selected model exceeded available memory under the recorded estimate. Do not substitute `llama-server.exe`.
- The native Windows dynamic reparse-point regression remains unverified. The model path replacement race between preflight and runtime open is disclosed in [SECURITY.md](../SECURITY.md); immediate rechecking cannot eliminate it, descriptor passing is runtime/OS-specific, and a private model copy adds model-sized storage and I/O.
- The MVP remains in development. Bare-metal Linux, constrained and shared-GPU workload evidence, held-out calibration, field-informed privacy requirements, license compatibility/legal review, and distribution/signing acceptance remain open. The exact-version GitHub advisory query was refreshed on 2026-11-06; see [DEPENDENCY-LICENSE-AUDIT.md](DEPENDENCY-LICENSE-AUDIT.md). See [VALIDATION.md](VALIDATION.md) for proof scope and limitations.
