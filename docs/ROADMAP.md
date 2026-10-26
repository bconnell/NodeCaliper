# Roadmap

These items describe planned development, not completed features.

## Foundation
* Native, dependency-light Rust CLI
* Read-only hardware inspection and explicit unknown data
* Overflow-safe physical-memory budget estimation
* Bounded CPU diagnostic and versioned JSON
* Read-only GGUF v2/v3 header identification with explicitly unvalidated contents
* Bounded, partial-aware architecture and file-type metadata discovery
* Local source, test and release-build checks

## Measured capability assessment
* Expanded, schema-aware GGUF and other model metadata parsing, full tensor table validation, strict compatibility checking and independently measured memory forecasting (not yet implemented)
* Dedicated OS adapters with real Windows/Linux test evidence
* Repeatable reports with precise units, explicit uncertainty and provenance
* Model/runtime-specific memory estimates calibrated against real workloads

## Controlled inference measurements
* One carefully selected local inference runtime, audited for licensing and security
* Explicit user opt-in, process ownership, timeout and cancellation
* Peak memory, latency and throughput measured in a real inference process
* End-to-end failure injection and tested cleanup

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
