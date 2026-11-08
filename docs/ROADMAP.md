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
* Dedicated OS adapters with native Windows, hosted Ubuntu 24.04 x86_64, and WSL2 Linux test evidence; bare-metal Linux remains required
* Repeatable reports with precise units, explicit uncertainty and provenance
* Model/runtime-specific memory estimates calibrated against real workloads
* Bounded GPU adapter inventory and source-qualified shared-memory observations are implemented on `main`; native Windows inventory and identity comparison are verified. The Linux command-line gate has passed in GitHub-hosted Ubuntu 24.04 and Ubuntu WSL2 on ext4; bare-metal Linux hardware validation and broader low-end evidence remain. See the exact-candidate evidence below.

## Controlled inference measurements
* Implemented candidate: opt-in local `llama-bench` process with bounded arguments/output/time, cancellation, process cleanup, and redacted reports. Its JSON parser checks average durations and throughput summaries against the run samples using tolerances aligned with the emitted precision, and derives nanosecond standard deviation from the raw samples. The producer's unsigned-integer deviation is checked only when its intermediate arithmetic is safe.
* Exact Windows and Linux gates, package/install evidence, remaining runtime limitations, and candidate hashes are recorded in [VALIDATION.md](VALIDATION.md). These local checks are not signed or broad-distribution proof.
* The UTF-8 metadata-string follow-up on candidate `d9d2cc4` passed serial all-target tests, formatting, Clippy, release build, and synthetic executable smoke checks. Windows PowerShell 5.1 parsed `scripts/check.ps1`. The complete wrapper on documentation candidate `1e0568d` stopped at its configured resource preflight before Cargo; that attempt is NOT RUN, not a product failure. See [VALIDATION.md](VALIDATION.md).
* Test-only commit `04ca773` adds executable CLI coverage that malformed UTF-8 in scalar and array metadata is rejected without exposing its value or selected path. The exact tree passed serial all-target tests (90 unit, 12 CLI integration, 3 text-quality), Clippy, formatting, and whitespace checks. The full wrapper was not run after its resource preflight stopped; see [VALIDATION.md](VALIDATION.md).
* The exact-candidate PowerShell wrapper attempt on `216e7cb` stopped at its 1 GiB physical-RAM preflight before Cargo, release build, or smoke. The wrapper sets one Cargo job and one test thread. This is a blocked preflight, not a gate pass; see [VALIDATION.md](VALIDATION.md).
* Refreshed exact-current source packaging passed on candidate `92266f6`: 78 archive entries, all 41 third-party license files, the new CLI regression, and a matching embedded VCS SHA. Cargo used `--no-verify`, so this proves archive contents only, not compilation or installation. See [VALIDATION.md](VALIDATION.md).
* Exact-current candidate `7d22d25` source archive verification and offline installation passed. The installed executable passed version, `inspect`, `evaluate`, and malformed-UTF-8 scalar/array redaction smokes. This is local package proof, not signed or broad distribution; see [VALIDATION.md](VALIDATION.md).
* Runtime-specific startup latency, application compatibility and predictor calibration remain unverified.
* Adapter capacity and AMDGPU driver-wide memory counters are observations only. Runtime-specific GPU allocation, model fit, integrated/discrete classification and inference calibration remain unverified.

## Local-first calibration (not yet implemented)

Calibration will use only benchmark reports that the user explicitly selects on their own machine. There will be no cloud service, account, telemetry, automatic collection, or silent report upload. Imported reports must be validated for schema version, measurement units, NodeCaliper/runtime versions, model characteristics, and hardware provenance; source reports remain under the user's control and are never modified or disclosed by calibration.

Calibration samples and held-out evaluation samples must be selected and tracked separately. Results must show the observed prediction errors, sample counts, uncertainty, and the hardware/runtime scope. Duplicate or overlapping samples must not appear in both sets. With insufficient evidence, the result is `not calibrated` or `insufficient evidence`; the tool must not invent accuracy or claim generalization across hardware classes that have not been measured. Future high-end and multi-GPU classes may be represented in the schema, but are not presumed compatible. Multi-host contributions remain a future, explicitly consented capability requiring privacy review and independent validation.

The current schema-v1 benchmark report records model file size, runtime build identifiers, request settings, measurements, physical-memory and OS-commit preflight values, minimum free disk space across the selected model/runtime filesystems, and GPU inventory. It does not record a NodeCaliper release version, sufficient sanitized model characteristics, or a full OS/CPU/total-memory hardware summary. Those provenance fields and their validation must be implemented before imported reports can support calibration across hardware classes.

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
* Publish practical guides for affordable systems and powerful workstations; pursue larger-model and multi-GPU measurement only with appropriate evidence

A capability is marked complete only after both implementation and relevant native executable validation exist.

## Verified evidence and remaining acceptance

- Full Windows and Linux x86_64 gates passed in GitHub-hosted run [42344230331](https://github.com/bconnell/NodeCaliper/actions/runs/42344230331) for corrected PR #10 candidate `c7da841`, merged as `1d32d9968ce965be5956c40e8989c9636be6c20d`. Windows Server 2022 x64 / PowerShell 5.1 passed formatting, warning-denied Clippy, release build, 98 unit + 12 CLI integration + 5 text-quality tests, positive and negative controls, source-package checks, extracted-package tests, offline installation and executable smokes; the reparse-point regression passed in checkout and extracted package. Ubuntu 24.04.5 x86_64 passed formatting, warning-denied Clippy, release build, 95 unit + 12 CLI integration + 5 text-quality tests, package checks, extracted-package tests, installation and executable smokes; the FIFO regression passed in checkout and extracted package. These are hosted OS-runner results, not bare-metal hardware evidence.
- PR #12 merged as `a051f9a7e31edb21edc422cd806bf6de93f43247`; its validated head `33af196c87d34e325fe50334bc068ceb751ff404` passed Windows Server 2022 x64 / PowerShell 5.1 and Ubuntu 24.04 x86_64 gates in run [42405352650](https://github.com/bconnell/NodeCaliper/actions/runs/42405352650). At the 2026-11-07 recheck, clean local and remote `main` were aligned at `c0cef57030d55115759a28db970febfc442e3408`. Since the locally gated code candidate `9bd354079508c84d66f74b25c9307e467a9413d3`, only documentation files changed; source, tests, manifests, scripts and workflows remained identical. The local gate on `9bd3540` passed formatting, warning-denied Clippy, 98 unit + 12 CLI + 5 text tests, release build and executable smokes, then stopped at the package stage's 1 GiB RAM guard before package creation or installation. The focused package-helper suite on `c0cef` ran 11 tests: 10 passed and one directory-symlink test skipped for Windows privilege. Follow-up resource checks varied above and below the 1 GiB threshold while a separate Rust build remained active, so the gate was held. The complete native Windows PowerShell 5.1 gate subsequently passed on documentation candidate `6ac0c4df3d836f1206f201b517c4caaa1613e068`, including package creation, extracted-package checks, offline installation and executable smokes; exact evidence is in [VALIDATION.md](VALIDATION.md#latest-local-windows-full-gate-6ac0c4d). Hosted Ubuntu is Linux user-space evidence, not bare-metal hardware or physical-host installation proof.
- The earlier Ubuntu WSL2/ext4 gate on `b76fc2c` also passed the FIFO regression. WSL2 remains Linux user-space evidence.
- Windows source-package verification and offline installation passed on `18c0120`; Linux source-package testing and installation now also pass in a hosted Ubuntu VM. There are no released binaries or signed installers. The short README demonstration used an installed Windows executable and synthetic input; it did not open a model or launch a runtime.
- Manual source review, automated analysis and executable security tests have different proof scopes. The completed 2026-11-07 source review on candidate `c0cef57030d55115759a28db970febfc442e3408` covered all 83 tracked paths and reported two high-confidence, low-severity local CWE-367 conditions: model-path replacement after preflight and runtime-executable replacement before process creation. At that reviewed revision both were unfixed. The later unmerged resource-headroom candidate adds a final regular-file/same-length model check immediately before launch; its regression passed on both hosted platforms. This narrows the model race, but same-size replacement, in-place modification and replacement after the check remain possible. Runtime-executable replacement after validation remains an open race. The earlier review ran no build, tests, inference, SAST/static analyzer, dedicated secret scanner or network/dependency check. Linux FIFO and child-privilege tests passed in hosted Linux validation; the Windows reparse-point test passed on a hosted Windows runner, while execution on the user's own Windows machine remains unverified.
- Resource-headroom candidate `5d4a5e714da5255708e50f6febaaacda6455be8a`, based on current remote `main` `c2b8df3e71831f3dcde5283a0b43b8a0bca21617`, passed full hosted Ubuntu 24.04 x86_64 and Windows Server 2022 x64 / PowerShell 5.1 gates in [run 42455804628](https://github.com/bconnell/NodeCaliper/actions/runs/42455804628). It is not merged. The local Windows full gate is incomplete: its 2026-11-08 invocation under PowerShell 7.6.9 stopped at the 1 GiB physical-RAM guard (727.8 MiB) before Cargo; `CONTRIBUTING.md` requires that gate before opening a PR. Exact test totals, archive hashes and limits are recorded in [VALIDATION.md](VALIDATION.md).
- No real inference was run. Representative low-end/shared-GPU measurements, bare-metal Linux installation, suitable-runtime/model evidence, held-out local-first calibration, runtime privacy observation, legal/license clearance, signed distribution and broad release acceptance remain open. The MVP is not release accepted.
