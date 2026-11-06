# Release acceptance

NodeCaliper is a locally operated, resource-aware model assessment tool.
A release claim requires proof of the actual supported executable behavior.
Passing a build or source-level test alone is not sufficient.

## MVP product contract

| Product area | Acceptance evidence |
| --- | --- |
| Host hardware | Native Windows/Linux CPU, memory and GPU adapter inspection compared with an independent OS view; source-qualified memory semantics and missing values reported accurately |
| Model inspection | Corrupt, truncated, oversized and adversarial GGUF inputs are bounded; unsupported formats receive a truthful result |
| Resource estimate | Checked arithmetic, declared assumptions, unit precision, pressure tests, abstention from unverifiable compatibility |
| Inference benchmark | A real supported runtime and model, measured throughput and process memory, plus clearly scoped timing; synthetic process tests do not satisfy runtime acceptance |
| Permissions | Opt-in owned-process launch, no unexpected downloads, child cleanup on timeout, no unrelated system or file changes |
| Output | Versioned parseable JSON, private-path redaction, precise provenance and explicit observation/estimate distinction |
| Minimum hardware | Evidence from systems with constrained RAM, integrated/shared graphics memory and limited storage; one heavyweight worker maximum; requested GPU layers alone are not device or memory evidence |
| Security | Tested input and resource bounds, dependency and licensing review, negative controls, failure recovery, honest limits, and a disclosed model-path replacement boundary between preflight and launch |
| User experience | Help and error messages correspond to real behavior; commands usable without privileged configuration |
| Distribution | Native release binaries, launch smoke tests, license notices, reproducible build instructions and verified documentation |

## Windows and Linux local release gates

1. Record the exact source revision, OS, CPU architecture and compiler version.
2. Check disk space, available physical memory and memory commit headroom before heavy work.
3. Run formatting, warning-free Clippy, unit tests, integration tests and real executable smoke tests.
4. Validate malformed inputs, arithmetic extremes, cancellation, clean error messages and fixture cleanup.
5. Measure binary size, runtime memory and elapsed work on representative modest hardware.
6. Verify README, command help, sample JSON, license, supported-platform matrix and test assertions.
7. If a source, manifest, script, configuration or validation contract changes, rerun affected proof.

GitHub Actions are additive when available; they do not replace native
Windows and Linux release testing. The scripts in `scripts/` are the
authoritative local entry points until their behavior is superseded
by equally strong reviewed tooling.

## Later privacy verification

The optional security-assessment subsystem requires its own threat model,
consent boundary, platform coverage and independent negative controls.
It must never imply that observing no network traffic proves that an
external runtime or complete computer is safe. Restricted observation
must be reported as unverified, and child-process resources must be
reclaimed after interrupts and failures.

## Release classification

- **Developed:** code exists, but supported native evidence is incomplete.
- **Validated:** an exact candidate passes its applicable executable and adversarial gates.
- **Shippable:** native packages and documented platform/runtime behavior are verified.
- **Complete:** MVP capabilities and all applicable release acceptance criteria above are satisfied.

## Current project status — 2026-11-06

The native Windows gate, source-package verification, extracted-package tests,
and local installation passed on exact candidate
`18c01201d7271ff27e5564c27ae9e04bc26d9289`. The full Linux gate, including the
FIFO regression, passed on exact candidate
`b76fc2c17841c6aba755b10639fb47b7a42587b9` in Ubuntu WSL2 from an ext4
worktree. The Windows product source, scripts, and manifests are unchanged
between those candidates, but the full Windows gate has not been rerun on
`b76fc2c`. WSL2 execution is not bare-metal Linux hardware evidence. The MVP
is still in development and is not release accepted: bare-metal Linux, real
inference, representative constrained/shared-GPU measurements, held-out
calibration, field-informed privacy requirements, license compatibility/legal
review, and signed or broad distribution acceptance have not been completed.
See [VALIDATION.md](VALIDATION.md) for exact proof scope. No public release or
signature is claimed.

An unfinished feature remains documented as such. No screenshot, check mark
or repository badge should imply broader support than the measured evidence.
