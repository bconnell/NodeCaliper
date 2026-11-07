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

## Legal, privacy and IP applicability — 2026-11-06

This is an engineering scope review, not legal advice or a compliance
certification.

| Area | Status | Current evidence and boundary |
| --- | --- | --- |
| NodeCaliper-controlled data flow | PASS for the reviewed local CLI scope | Source review found no account service, upload endpoint, telemetry client or bundled runtime/model. The caller selects local model/runtime paths; NodeCaliper omits those paths from its reports. Standard output and any redirected report remain under the caller's control. |
| Privacy rights, consent, retention and children's-data workflows | NOT APPLICABLE to current product-operated collection | The reviewed CLI has no hosted service, account, telemetry or server-side personal-data collection workflow, and no child-directed feature. Reassess if hosted services, collection, targeting or automatic export are added. The selected third-party runtime remains outside NodeCaliper's control. |
| Payments, subscriptions, advertising, marketing, session replay and third-party web embeds | NOT APPLICABLE to the current CLI | None of these product workflows is implemented. Reassess if a commercial service, website tracking or data-collection feature is added. |
| Third-party intellectual property and binary distribution | EXTERNAL ACTION REQUIRED | The project declares MPL-2.0. The dependency-license inventory is dated 2026-10-26; license compatibility and the Apple SDK/Xcode distribution question remain unresolved, and no legal clearance is claimed. User-selected runtime and model licenses are not audited or bundled by NodeCaliper. Resolve target-specific notices and distribution terms before shipping binaries. |

These statuses describe the current product scope only. They do not determine
which laws apply to a particular user, jurisdiction, model or external runtime.

## Release classification

- **Developed:** code exists, but supported native evidence is incomplete.
- **Validated:** an exact candidate passes its applicable executable and adversarial gates.
- **Shippable:** native packages and documented platform/runtime behavior are verified.
- **Complete:** MVP capabilities and all applicable release acceptance criteria above are satisfied.

## Current project status — 2026-11-06

The native Windows PowerShell 5.1 full gate passed on code/test candidate 21f7c14d942c6f44d649a636aa4b2caec731d1cd: formatting, warning-free Clippy, 97 unit, 12 CLI integration, and 5 text-quality tests, release build, two positive synthetic GGUF smokes, and four negative controls. Exact evidence is in [VALIDATION.md](VALIDATION.md). Rust source, tests, manifests, and gate scripts are unchanged at current main e58a84d6a80f4796f703120dede3132cb8c4884b, but a new full native Windows gate has not run on that repository commit.

The full Linux gate passed on exact current code/test candidate e58a84d6a80f4796f703120dede3132cb8c4884b in GitHub-hosted Ubuntu 24.04.5 x86_64 run [42325869179](https://github.com/bconnell/NodeCaliper/actions/runs/42325869179). Rust/Cargo 1.96.0; 95 unit, 12 CLI integration and 5 text-quality tests passed, along with formatting, warning-denied Clippy, release build, and positive and negative executable smoke checks. The Linux FIFO opener regression and PR_SET_NO_NEW_PRIVS child test both passed. This provides Linux user-space and filesystem evidence in a hosted VM; it is not independent bare-metal Linux hardware evidence.

An earlier full Linux gate on b76fc2c17841c6aba755b10639fb47b7a42587b9 ran in Ubuntu WSL2 from ext4 and passed the FIFO and PR_SET_NO_NEW_PRIVS tests. The WSL UID 1000 issue was avoided by using the existing root account; /mnt/c special-file limitations were avoided with ext4. No WSL account or system configuration was changed. Earlier source-package verification and offline installation remain on candidate 18c01201d7271ff27e5564c27ae9e04bc26d9289; they were not repeated on e58a84d.

The native Windows reparse-point regression remains unverified. Real inference, representative constrained/shared-GPU measurements, held-out calibration, field-informed privacy requirements, license compatibility/legal review, installation on a physical Linux host, and signed or broad distribution acceptance remain incomplete. The MVP remains in development and is not release accepted. No public release or signature is claimed.
