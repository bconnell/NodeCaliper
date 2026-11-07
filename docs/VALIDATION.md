# Validation evidence

This document records proof against exact candidates. A passing result applies to the source and checks identified below; it does not transfer to an unlisted platform or release package.

## Reproduce the local gates

Use Rust and Cargo 1.96.0 for the validated toolchain. Rust 1.74 is declared as the minimum version, but that toolchain has not been verified.

On Windows x64, run the repository gate from PowerShell 5.1 or later:

    .\scripts\check.ps1

On Linux x86_64, run it from the repository root:

    sh scripts/check.sh

Both gates enforce their memory, commit-headroom and disk preflights, use one Cargo build job, run tests serially, build the release executable, and exercise synthetic executable checks. A failed preflight stops the gate before Cargo. The workflow does not download models or launch an inference runtime.

## Native Windows x64 code gate

Exact code/test candidate `21f7c14d942c6f44d649a636aa4b2caec731d1cd` passed `scripts/check.ps1` under Windows PowerShell 5.1 with Rust/Cargo 1.96.0. Formatting, warning-denied Clippy, 97 unit tests, 12 CLI integration tests, 5 text-quality tests, and the locked release build passed. Positive synthetic GGUF metadata/redaction and tensor-structure checks passed, as did four negative controls.

The release executable was 522,240 bytes, SHA-256 `C0C741FB817DF5164AB2F2C8E573005B40F003A2BDF39EF9007C326F2A96CC30`. The Rust source, tests, manifests and gate scripts remain unchanged through code/test candidate `e58a84d`; the full native Windows gate has not been rerun on later main commits.

## Linux x86_64 full gate

The exact documentation candidate `2096770b133064b882799535cdb5c5d35c85c2b6`, descended from code/test candidate `e58a84d`, passed GitHub Actions run [42327267785](https://github.com/bconnell/NodeCaliper/actions/runs/42327267785). The runner was a GitHub-hosted Ubuntu 24.04.5 x86_64 VM using Rust/Cargo 1.96.0 and the repository's `scripts/check.sh` gate.

Formatting, warning-denied Clippy, the release build, 95 unit tests, 12 CLI integration tests and 5 text-quality tests passed. The Linux FIFO regression `fifo_open_is_nonblocking_before_regular_file_validation` and child-process `PR_SET_NO_NEW_PRIVS` test passed. Synthetic metadata-redaction and bounded-tensor checks and the gate's negative controls passed. This is hosted Linux user-space and filesystem evidence. It does not establish bare-metal Linux hardware or installation behavior.

The earlier full gate on `b76fc2c17841c6aba755b10639fb47b7a42587b9` passed in Ubuntu WSL2 from an ext4 worktree, including the FIFO test. WSL2 provides Linux user-space evidence and remains distinct from bare-metal Linux. The hosted run above provides Linux user-space evidence for the identified candidate.

The first workflow attempt stopped before repository checks because it tried to execute a tracked mode-100644 shell script directly. The workflow was corrected to invoke the documented `sh scripts/check.sh` command. The corrected full gate passed on `e58a84d` and again on documentation candidate `2096770`.

## Source package and first-run demonstration

On Windows candidate `18c01201d7271ff27e5564c27ae9e04bc26d9289`, offline Cargo source-package verification passed. The 78-file archive was 120,983 bytes, SHA-256 `0DE02A35106611060BE145575E77ABBEF8B09530BDE7D4CD92089EC3B52EF64C`, and included all 41 dependency license/notice files. The extracted package passed 97 unit, 12 CLI integration and 5 text-quality tests; offline installation and installed-executable smoke checks passed. This is source-package and Windows installation evidence, not a signed installer or published binary.

The README first-run commands were exercised with the installed executable on documentation candidate `d752f8384ba11e2146b8d00da1da3fe63da66695`. `--version`, `inspect --json`, and a synthetic `evaluate --model-bytes 4294967296 --json` run succeeded. The estimate reported `exceeds_estimated_budget` and `inference_verified: false`. The demonstration used only the supplied byte count; it opened no model and launched no runtime.

## Security and privacy evidence

- The Linux FIFO regression and `PR_SET_NO_NEW_PRIVS` child test passed in the hosted Linux gate. The earlier WSL2/ext4 gate also passed the FIFO regression.
- Manual source review covered all 76 tracked files on code candidate `4661127`. A separate static security scan recorded partial coverage, one low-severity CWE-367 model-path replacement finding, six inherited follow-up surfaces and two deferred items. It is not complete security coverage.
- The model-file replacement race remains: the benchmark validates a path before launch, and the selected runtime later reopens that path. `SECURITY.md` documents the boundary. No runtime-compatible, cross-platform mitigation has been verified.
- Native Windows execution of the reparse-point regression remains unverified. No real runtime/model inference, GPU allocation, model compatibility or network-privacy observation was tested.

A point-in-time GitHub advisory query for the 23 locked registry packages on 2026-11-06 returned no matching advisories. This does not replace continuous monitoring, a complete dependency audit or license clearance. The dependency license inventory is dated 2026-10-26; target-specific distribution terms still need review.

## Remaining release evidence

Bare-metal Linux hardware and installation, a fresh full native Windows gate on current main, native Windows reparse-point execution, real inference with a suitable selected runtime/model pair, representative low-end and shared-GPU measurements, held-out local-first calibration, runtime privacy observation, legal/license clearance, signed distribution and release artifacts remain open. The repository has no published release. The MVP remains in development and is not release accepted.
