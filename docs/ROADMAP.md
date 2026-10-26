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

- Source and test commit `dbfa57ae31df57c2f168ce46b27b5ae426618716` fixes two test fixtures that previously assumed a package-local `target` directory. They now create and clean artifacts beside the Cargo test executable, so the suite also works from an extracted source archive with an external target directory.
- The exact clean commit passed the native Windows PowerShell 5.1 `scripts/check.ps1` gate: formatting, Clippy with warnings denied, 94 unit + 12 CLI integration + 5 text-quality tests, release build, synthetic GGUF summary/redaction and tensor-structure smokes, and four negative controls. It used one Cargo job and one test thread. See [VALIDATION.md](VALIDATION.md) for exact evidence and hashes.
- The exact-source archive contains 78 files and embeds the matching VCS SHA. All 111 tests compiled and passed after extracting that archive and directing Cargo output to a separate repository-local target directory. The archive was created with `--no-verify`; this package-test result does not claim Cargo's package verification or an installed release.
- A follow-up `inspect --json` on the exact release executable observed one Windows host with 4 logical processors, 6,376,402,944 bytes total RAM, and an AMD Radeon Vega 6 adapter. DXGI reported 2,132,373,504 bytes dedicated-video capacity and 3,188,201,472 bytes shared-system maximum. These are one-host capacity observations, not free GPU memory, runtime allocation, representative low-end coverage, or model-fit evidence.
- On exact documentation and hardware-evidence candidate `49625a09237681d17bfb31cf020b1291da69020e`, `cargo package --locked --offline -j 1` passed package verification. The archive contains 78 files, embeds the matching VCS SHA, and is 114,045 bytes (SHA-256 `A7CB9D60CB80F488392D7BA468462810A144783547743ABDC460E1CEF4B7DA72`). The extracted-source test suite remains separately verified on the exact source/test commit above; this package step did not install or publish a release.
- The Linux benchmark child privilege-gain mitigation (`PR_SET_NO_NEW_PRIVS`) and its Linux-only regression test are present in current source. WSL2's full wrapper passed the same launch code and test on exact SHA `6359589adb32bffbf630e3c62416a6def80b9714`; `git diff` and `git blame` confirm those lines are unchanged through the current code. This is WSL2 user-space evidence, not native Linux host validation; the current full Linux wrapper has not been rerun.
- Local `main` is the active integration branch; no push was performed. The last live remote-main observation remains `4e8c02e106bbbf9e3c41b2cb3c985469d8fba97a` and should be refreshed before any publication decision.
- No runtime/model path was supplied, so real inference remains untested. Native Linux execution, representative low-end/shared-GPU fit, held-out calibration, field-informed privacy requirements, formal security review, and signed/broad release acceptance remain open.
