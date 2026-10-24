# Roadmap

These items describe planned development, not completed features.

## Foundation
* Native, dependency-light Rust CLI
* Read-only hardware inspection and explicit unknown data
* Overflow-safe physical-memory budget estimation
* Bounded CPU diagnostic and versioned JSON
* Local source, test and release-build checks

## Measured capability assessment
* Bounded metadata parsers for selected model formats
* Dedicated OS adapters with real Windows/Linux test evidence
* Repeatable reports with precise units, explicit uncertainty and provenance
* Model/runtime-specific memory estimates calibrated against real workloads

## Controlled inference measurements
* One carefully selected local inference runtime, audited for licensing and security
* Explicit user opt-in, process ownership, timeout and cancellation
* Peak memory, latency and throughput measured in a real inference process
* End-to-end failure injection and tested cleanup

## Public usefulness
* Compare reproducible measurements across hardware classes without exposing private machine data
* Publish validation methodology and opt-in, consented sample data
* Evaluate prediction quality on held-out machines and abstain from unreliable predictions
* Release practical guides for modest systems and offline operation

A capability is marked complete only after both implementation and relevant native executable validation exist.
