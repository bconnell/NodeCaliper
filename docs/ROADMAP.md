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
* Bounded GGUF metadata and tensor-table structural validation is implemented on the current local candidate; strict compatibility checking, other model formats and independently measured memory forecasting remain unimplemented
* Dedicated OS adapters with Windows-native and WSL2 Linux test evidence; a native Linux host remains required
* Repeatable reports with precise units, explicit uncertainty and provenance
* Model/runtime-specific memory estimates calibrated against real workloads
* Bounded GPU adapter inventory and source-qualified shared-memory observations are implemented on `main`; native Windows inventory and identity comparison are verified, and the Linux gate passes in WSL2. Native Linux host validation and broader low-end hardware evidence remain.

## Controlled inference measurements
* Implemented candidate: opt-in local `llama-bench` process with bounded arguments/output/time, cancellation, process cleanup, strict JSON parsing and redacted reports.
* The full native Windows wrapper passed on exact clean candidate `d4f3760123138dda27de78208306685ef86fa114`; a compiled package and isolated Cargo installation passed on `d3670d1a0b7a7d91b9ce2e88b1888487520df362`. See [VALIDATION.md](VALIDATION.md) for exact results. The WSL2 wrapper's last recorded pass remains on code candidate `84ab9aa`. Real runtime/model acceptance is still required before calling the inference path validated; current process tests use synthetic local child processes. Native Linux host validation remains open.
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
