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
| Security | Tested input and resource bounds, dependency and licensing review, negative controls, failure recovery, honest limits, and disclosed model-path and runtime-executable replacement boundaries |
| User experience | Help and error messages correspond to real behavior; commands usable without privileged configuration |
| Distribution | Native release binaries, launch smoke tests, license notices, reproducible build instructions and verified documentation |

The local checks create a validation-only Windows ZIP or Linux TAR.GZ under
`target/check/native-packages/`. They verify package contents and hashes,
extract the archive, and smoke-test the extracted executable. This is an
implementation of the package gate, not by itself a passed result or release
approval. Archives are not uploaded or published. Third-party license
clearance and supported Linux baseline evidence remain separate release gates.

## Windows and Linux local release gates

1. Record the exact source revision, OS, CPU architecture and compiler version.
2. Check disk space, available physical memory and memory commit headroom before heavy work.
3. Run formatting, warning-free Clippy, unit tests, integration tests and real executable smoke tests.
4. Validate malformed inputs, arithmetic extremes, cancellation, clean error messages and fixture cleanup.
5. Measure binary size, runtime memory and elapsed work on representative modest hardware.
6. Verify README, command help, sample JSON, license, supported-platform matrix and test assertions.
7. If a source, manifest, script, configuration or validation contract changes, rerun affected proof.

GitHub Actions can provide independent OS-native checks on hosted Windows
and Linux runners. They do not establish bare-metal hardware behavior or
replace the repository's local gates. Record the runner and exact candidate;
the scripts in `scripts/` remain the authoritative local entry points.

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
| Third-party intellectual property and binary distribution | EXTERNAL ACTION REQUIRED | The project declares MPL-2.0. The dependency-license inventory is dated 2026-10-26. Current dependency metadata indicates the Apple-derived `dispatch2`/`objc2` chain is not selected for the documented Windows/Linux targets, but this is not a compiled-artifact SBOM or legal opinion. The Apple SDK/Xcode uncertainty applies to possible Apple-targeted distribution, which NodeCaliper does not claim. License compatibility and distribution-specific review for Windows/Linux remain unresolved; no legal clearance is claimed. User-selected runtime and model licenses are not audited or bundled by NodeCaliper. Resolve target-specific notices and distribution terms before shipping binaries. |

These statuses describe the current product scope only. They do not determine
which laws apply to a particular user, jurisdiction, model or external runtime.

## Release classification

- **Developed:** code exists, but supported native evidence is incomplete.
- **Validated:** an exact candidate passes its applicable executable and adversarial gates.
- **Shippable:** native packages and documented platform/runtime behavior are verified.
- **Complete:** MVP capabilities and all applicable release acceptance criteria above are satisfied.

## Verified platform evidence

PR #9's Windows x64 PowerShell 5.1 gate passed on GitHub-hosted Windows Server 2022 in run [42340358918](https://github.com/bconnell/NodeCaliper/actions/runs/42340358918). It tested merge candidate `7d0cbc5432fa4f5468d30aa6885f79cc696ed057` (head `1a1787a2cc9d835a079181dd2c1ddfa45472477f`, base `fc1c20a2f0c5502d53d7a6a5728d8b509269f7f4`): formatting, warning-denied Clippy, 97 unit tests, 12 CLI integration tests, 5 text-quality tests, the release build, and positive and negative executable controls passed. The 81-file source archive contained all 41 third-party license files; its size was 111,015 bytes and SHA-256 was `D7F94492CA97428B8ADD764B549C501E39A0F54EE9CB4ED6B9CF60824B095DEA`. Extracted-package tests, offline installation and installed-executable smokes passed. This is hosted Windows runner evidence, not physical hardware measurement.

The same PR #9 run passed the Linux x86_64 gate and extracted source-package installation on a GitHub-hosted Ubuntu 24.04.5 VM. It passed formatting, warning-denied Clippy, the release build, 95 unit tests, 12 CLI integration tests and 5 text-quality tests, plus executable controls, the FIFO regression and the `PR_SET_NO_NEW_PRIVS` child test. Extracted-package tests, temporary installation and installed-executable smokes passed. This is hosted Linux user-space and filesystem evidence, not bare-metal hardware or physical-host installation evidence. Exact candidates and artifact details are in [validation evidence](VALIDATION.md).

PR #10's corrected head `cc2ab2b67578c0d28df888c8304e06add6e82ed5` passed Windows and Ubuntu jobs in GitHub-hosted run [42344230331](https://github.com/bconnell/NodeCaliper/actions/runs/42344230331), generated candidate `c7da841d0eba398582762ded857d4159654147fe`, and merged as `1d32d9968ce965be5956c40e8989c9636be6c20d`. The Windows Server 2022 x64 / PowerShell 5.1 job passed formatting, warning-denied Clippy, release build, 98 unit tests, 12 CLI integration tests, 5 text-quality tests, positive and negative controls, package verification, extracted-package tests, offline installation and installed-executable smokes. The final-component file-symlink regression passed in checkout and package suites with the required CI setting active. Its 81-file source archive included all 41 third-party license files, was 113,241 bytes, and had SHA-256 `ACE6AB0B0DCC110A0FA9B0AA80C9D729AE58647BA07A742E264E5FD805188AE3`. The Ubuntu 24.04.5 x86_64 job passed its full gate and package installation checks, including the FIFO regression; its archive SHA-256 was `6767aba6943111a0b12868381a768653d345f0463f39faf5bead177ea2186d21`. These are hosted OS-runner results, not physical-hardware measurements; the parent-directory and model-replacement boundaries remain unchanged. Exact details are in [validation evidence](VALIDATION.md).

The earlier Linux full gate passed on documentation candidate `2096770b133064b882799535cdb5c5d35c85c2b6` in run [42327267785](https://github.com/bconnell/NodeCaliper/actions/runs/42327267785). It remains historical exact-candidate evidence.

An earlier Ubuntu WSL2/ext4 run on `b76fc2c` passed the FIFO regression. It remains WSL2 Linux user-space evidence, distinct from the hosted Ubuntu run above and from bare-metal Linux. No signed installer or published release exists. The validation archives are local gate outputs, not distributed binaries.

PR #12's Windows and Linux package gates passed GitHub Actions run [42355539029](https://github.com/bconnell/NodeCaliper/actions/runs/42355539029) for generated merge candidate `2684a2e5982428fd5df3bd096f756d11c09aeaea` (base `bd1b5eee28d3268e2826543eb907a5b5188d9a84`, PR head `aa880b5d45fc2d4263855f16622f8316a09259d8`). The Windows x64 / PowerShell 5.1 and Ubuntu 24.04 x86_64 hosted jobs passed their native gates and validation-package checks. The exact test counts, package hashes and security-review boundary are in [validation evidence](VALIDATION.md). The local full gate was not run on this candidate because the physical-memory preflight was below 1 GiB. Hosted VM results do not establish bare-metal Linux hardware or local-gate completion. These checks do not publish or sign packages, clear third-party licenses, or establish a supported older Linux baseline.

The documentation-only PR head `dd7226b7cd3003dcf0e2b991793cb4e195fd626f` passed both hosted jobs in run [42362029925](https://github.com/bconnell/NodeCaliper/actions/runs/42362029925). On local Windows, the full gate was attempted at exact local documentation candidate `a84dc878689c1e240b265b5c087cfc8745c637af`. The package stage stopped at its 1 GiB physical-memory safeguard before extraction and package smoke checks, so the local gate is incomplete and not a pass. See the [exact local attempt evidence](VALIDATION.md#local-windows-full-gate-attempt-2026-11-07).

PR #12 has since merged into `main` as `a051f9a7e31edb21edc422cd806bf6de93f43247`. Its validated head `33af196c87d34e325fe50334bc068ceb751ff404` passed Ubuntu 24.04 x86_64 and Windows Server 2022 x64 / PowerShell 5.1 gates in run [42405352650](https://github.com/bconnell/NodeCaliper/actions/runs/42405352650); the merge tree exactly matches that head's tree. The local Windows gate on code candidate `9bd3540` passed formatting, warning-denied Clippy, 98 unit + 12 CLI + 5 text-quality tests, release build and executable smokes, then stopped at its 1 GiB physical-RAM safeguard before package creation, extraction or installation. The focused package-helper suite on documentation candidate `c0cef57030d55115759a28db970febfc442e3408` ran 11 tests: 10 passed and the directory-symlink case was skipped for Windows privilege. The complete local Windows PowerShell 5.1 gate subsequently passed on documentation candidate `6ac0c4df3d836f1206f201b517c4caaa1613e068`, including package creation, extracted-source checks, offline installation and installed-executable smokes; exact evidence is in [validation](VALIDATION.md#latest-local-windows-full-gate-6ac0c4d). The validation archive remains unpublished and unsigned.

PR #14 merged as `3eff16410ca9281989cc238d0fb96461bf4e52ed`; its path-remapping and package-privacy checks passed the full local Windows PowerShell 5.1 gate on both the PR head and post-merge `main`, and hosted Ubuntu 24.04 x86_64 plus Windows Server 2022 x64 gates passed in run [42440169563](https://github.com/bconnell/NodeCaliper/actions/runs/42440169563). The exact six-file security diff review found no reportable findings, with the documented model-file replacement race kept out of scope. Exact revisions, test counts, archive hashes and limitations are recorded in [validation evidence](VALIDATION.md). This evidence improves the Windows/Linux build workflow; it does not establish bare-metal Linux, real inference, broad calibration, signed distribution or release acceptance.

PR #16 merged as `0f34508f028bd53b1e7fd363c3e07923a9201002` from validated head `ebdfabc91987f4ca8e9abbc7f52a10d5fc9782ab`. The exact PR head passed hosted Ubuntu 24.04 x86_64 and Windows x64 PowerShell 5.1 gates in [run 42471055609](https://github.com/bconnell/NodeCaliper/actions/runs/42471055609), and the complete native Windows PowerShell 5.1 gate passed again on post-merge `main`. On Windows, formatting, warnings-denied Clippy, 105 unit tests, 12 CLI tests, 5 text-quality tests, the locked release build, executable controls, source archive, offline install, extracted-package tests and installed-executable smokes passed. The package helper ran 15 tests: 14 passed and one directory-symlink privilege case was skipped. The Linux selected-file filesystem regression was reproduced before the fix and passed on the fixed candidate. The hosted Linux result is Linux user-space/filesystem evidence, not bare-metal hardware evidence; the current local WSL environment did not complete a gate. The sealed parent-only security diff scan `e3a12f1e-85d5-444e-b21a-675c4eca93c2` covered the exact `c2b8df3e71831f3dcde5283a0b43b8a0bca21617..0f34508f028bd53b1e7fd363c3e07923a9201002` merge diff, reviewed all 12 changed files and reported zero findings; it is not SAST, secret scanning, DAST, runtime-network testing or bare-metal Linux validation. The model-file and runtime-executable replacement intervals remain open. No real inference, release publication, license clearance or complete MVP acceptance is claimed; see [exact evidence and hashes](VALIDATION.md).

Bare-metal Linux hardware and installation, real inference, representative constrained/shared-GPU measurements, held-out calibration, runtime privacy observation, complete security coverage, and legal/license clearance remain open. The MVP remains in development and is not release accepted.
