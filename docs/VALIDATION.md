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

Earlier exact code/test candidate `21f7c14d942c6f44d649a636aa4b2caec731d1cd` passed `scripts/check.ps1` under Windows PowerShell 5.1 with Rust/Cargo 1.96.0. Formatting, warning-denied Clippy, 97 unit tests, 12 CLI integration tests, 5 text-quality tests, and the locked release build passed. Positive synthetic GGUF metadata/redaction and tensor-structure checks passed, as did four negative controls.

The release executable was 522,240 bytes, SHA-256 `C0C741FB817DF5164AB2F2C8E573005B40F003A2BDF39EF9007C326F2A96CC30`. A later full Windows gate passed on corrected PR #10 candidate `c7da841d0eba398582762ded857d4159654147fe`, merged as `1d32d9968ce965be5956c40e8989c9636be6c20d`; exact run details are below. The two subsequent `main` commits `191610c` and `e6b47e2` contain documentation changes only. No full gate was rerun on those documentation-only commits; the Rust source, tests, manifests and gate scripts are unchanged from the tested merge commit.

## Linux x86_64 full gate

The exact documentation candidate `2096770b133064b882799535cdb5c5d35c85c2b6`, descended from code/test candidate `e58a84d`, passed GitHub Actions run [42327267785](https://github.com/bconnell/NodeCaliper/actions/runs/42327267785). The runner was a GitHub-hosted Ubuntu 24.04.5 x86_64 VM using Rust/Cargo 1.96.0 and the repository's `scripts/check.sh` gate.

Formatting, warning-denied Clippy, the release build, 95 unit tests, 12 CLI integration tests and 5 text-quality tests passed. The Linux FIFO regression `fifo_open_is_nonblocking_before_regular_file_validation` and child-process `PR_SET_NO_NEW_PRIVS` test passed. Synthetic metadata-redaction and bounded-tensor checks and the gate's negative controls passed. This is hosted Linux user-space and filesystem evidence. It does not establish bare-metal Linux hardware or installation behavior.

The earlier full gate on `b76fc2c17841c6aba755b10639fb47b7a42587b9` passed in Ubuntu WSL2 from an ext4 worktree, including the FIFO test. WSL2 provides Linux user-space evidence and remains distinct from bare-metal Linux. The hosted run above provides Linux user-space evidence for the identified candidate.

The first workflow attempt stopped before repository checks because it tried to execute a tracked mode-100644 shell script directly. The workflow was corrected to invoke the documented `sh scripts/check.sh` command. The corrected full gate passed on `e58a84d` and again on documentation candidate `2096770`.

An earlier Linux source-package installation check passed in GitHub Actions run [42333987928](https://github.com/bconnell/NodeCaliper/actions/runs/42333987928). The job tested generated PR merge candidate `e343c97a9306e68d20771068470ede52b88ca8c0`, combining PR head `39aa749bcd06dab4a2ca48be843650855c6f40d0` with base `4276fc753f864c41f16bda99541f630c09d848e7`. The merged main commit is `db1feeb4a57bddb95432be2b007157311f2db5db`; its Git tree matches the tested candidate exactly (`84cee19a9bda4bbcf3fee7fffafa62f508b74134`). The runner was GitHub-hosted Ubuntu 24.04.5 x86_64 with Rust/Cargo 1.96.0.

The full Linux gate passed formatting, warning-denied Clippy, release build, 95 unit tests, 12 CLI integration tests and 5 text-quality tests, plus the synthetic positive/negative controls, FIFO regression and `PR_SET_NO_NEW_PRIVS` regression. The generated `.crate` archive had 80 entries, was 102.4 KiB compressed, included all 41 tracked third-party license files, and had SHA-256 `a61c5391a268ac74fb4b91509d89b96f9c62eead4f91f4ebf6b83b4e5ac3f66d`. Tests passed again from the extracted package; installation into a temporary prefix and installed-executable version, inspect, evaluate and negative-control smokes passed. Cargo's VCS marker matched the tested revision; Cargo documents this metadata as best-effort and says it does not prove that every packaged byte matches the Git tree ([Cargo package documentation](https://doc.rust-lang.org/cargo/commands/cargo-package.html)).

This verifies the source package and installed executable in a hosted Linux VM. It is not bare-metal Linux hardware evidence, installation on a physical Linux host, a signed installer or prebuilt release binary, or real inference evidence.

## PR #9 cross-platform source-package candidate

GitHub Actions run [42340358918](https://github.com/bconnell/NodeCaliper/actions/runs/42340358918) completed successfully for PR #9. It tested generated merge candidate `7d0cbc5432fa4f5468d30aa6885f79cc696ed057`, combining PR head `1a1787a2cc9d835a079181dd2c1ddfa45472477f` with base `fc1c20a2f0c5502d53d7a6a5728d8b509269f7f4`. Both jobs checked out this candidate; the Linux job completed before Windows began.

The Ubuntu 24.04.5 x86_64 hosted VM passed formatting, warning-denied Clippy, the release build, 95 unit tests, 12 CLI integration tests and 5 text-quality tests. Its source-package check, extracted-package tests, temporary installation and installed-executable smokes also passed. This is Linux user-space and filesystem evidence from a hosted VM, not bare-metal hardware or physical-host installation evidence.

The Windows Server 2022 x64 hosted runner passed the PowerShell 5.1 gate: formatting, warning-denied Clippy, 97 unit tests, 12 CLI integration tests, 5 text-quality tests, the release build, and positive and negative executable controls. The 81-file source archive included all 41 third-party license files, was 111,015 bytes, and had SHA-256 `D7F94492CA97428B8ADD764B549C501E39A0F54EE9CB4ED6B9CF60824B095DEA`. Its provenance identified the tested merge candidate. The Windows package check compared package files through Git clean filters against the candidate's committed blobs, then passed extracted-package tests, offline installation and installed-executable smokes. These are hosted Windows runner results, not physical-hardware measurements.

The first run had exposed a Windows line-ending mismatch in a raw byte comparison. The revised Git-blob identity check passed in the run above. Neither PR #9 hosted job ran a real inference runtime/model pair. Its Ubuntu result does not establish bare-metal Linux behavior, and its Windows job did not exercise reparse-point handling; PR #10 adds that regression below. These runs do not establish representative physical GPU performance.

## Windows final-component reparse-point regression

The corrected PR #10 head `cc2ab2b67578c0d28df888c8304e06add6e82ed5` passed hosted run [42344230331](https://github.com/bconnell/NodeCaliper/actions/runs/42344230331), generated merge candidate `c7da841d0eba398582762ded857d4159654147fe`, and merged as `1d32d9968ce965be5956c40e8989c9636be6c20d`. On Windows Server 2022 x64 / PowerShell 5.1, `model::tests::safe_model_open_rejects_a_final_component_reparse_point` passed in the checkout suite and again in the extracted source-package suite; the full gate passed 98 unit tests, 12 CLI integration tests, 5 text-quality tests, formatting, warning-denied Clippy, release build, positive and negative controls, package verification, offline installation and installed-executable smokes. The test's required CI setting prevented missing symlink privilege from silently skipping the assertion. The 81-file Windows package included all 41 third-party license files, was 113,241 bytes, and had SHA-256 `ACE6AB0B0DCC110A0FA9B0AA80C9D729AE58647BA07A742E264E5FD805188AE3`.

The same run's Ubuntu 24.04.5 x86_64 job passed formatting, warning-denied Clippy, release build, 95 unit tests, 12 CLI integration tests, 5 text-quality tests, package verification, extracted-package tests, installation and installed-executable smokes. The FIFO regression passed in checkout and extracted-package suites; the 81-entry Linux package SHA-256 was `6767aba6943111a0b12868381a768653d345f0463f39faf5bead177ea2186d21`. These are hosted OS-runner results, not bare-metal hardware evidence. The Windows test does not cover parent-directory redirection or replacement by another regular file; the model-file replacement race remains separate.

On local Windows, the regression returns early only when symlink creation reports `ERROR_PRIVILEGE_NOT_HELD` (1314) and `NODECALIPER_REQUIRE_WINDOWS_SYMLINK_TEST` is unset. Other errors fail the test. The Windows CI job sets that variable to `1`, so missing symlink privilege cannot produce a passing gate without running the reparse assertion. A local early return is not evidence that reparse-point rejection passed.

## Source package and first-run demonstration

On Windows candidate `18c01201d7271ff27e5564c27ae9e04bc26d9289`, offline Cargo source-package verification passed. The 78-file archive was 120,983 bytes, SHA-256 `0DE02A35106611060BE145575E77ABBEF8B09530BDE7D4CD92089EC3B52EF64C`, and included all 41 dependency license/notice files. The extracted package passed 97 unit, 12 CLI integration and 5 text-quality tests; offline installation and installed-executable smoke checks passed. This is source-package and Windows installation evidence, not a signed installer or published binary.

The README first-run commands were exercised with the installed executable on documentation candidate `d752f8384ba11e2146b8d00da1da3fe63da66695`. `--version`, `inspect --json`, and a synthetic `evaluate --model-bytes 4294967296 --json` run succeeded. The estimate reported `exceeds_estimated_budget` and `inference_verified: false`. The demonstration used only the supplied byte count; it opened no model and launched no runtime.

## Security and privacy evidence

- The Linux FIFO regression and `PR_SET_NO_NEW_PRIVS` child test passed in the hosted Linux gate. The earlier WSL2/ext4 gate also passed the FIFO regression.
- The earlier manual review and scan on code candidate `4661127` covered 76 files and recorded partial coverage with one low-severity model-path replacement finding. That result is historical and is superseded by the completed repository-wide source review on `c0cef57030d55115759a28db970febfc442e3408`.
- The 2026-11-07 source review on `c0cef57030d55115759a28db970febfc442e3408` covered all 83 tracked paths with complete coverage across four surfaces. It reported two high-confidence, low-severity local CWE-367 path-replacement conditions: the model path can change after memory preflight, and the selected benchmark executable can change after validation but before process creation. Both require local write or redirect access and a narrow timing window; no remote trigger, privilege escalation, elevated deployment or shared-writable-path exposure was established. No additional source-supported issue was identified in the remaining documentation, scripts, lockfile, notices or third-party license files.
- This was manual source review, not an automated static analyzer. It ran no build, tests, inference, SAST, dedicated secret scanner or network/dependency check. The dated advisory-query result below was not reverified during it. No simple cross-platform identity-pinning mitigation was verified; both path risks remain disclosed and unfixed.
- The Linux FIFO and child-privilege regressions passed in hosted Linux validation, and the Windows final-component reparse test passed on a hosted Windows runner. Execution on the user's own Windows machine remains unverified. No real runtime/model inference, GPU allocation, model compatibility or network-privacy observation was tested.

A point-in-time OSV batch query on 2026-11-07 covered all 23 locked registry package versions from `Cargo.lock` blob `5842a89d369c6c5a2da158b6ff3d9ca72fb81c76`; it returned 23 result items, no vulnerability records and no pagination tokens. A current crates.io metadata query returned declared license fields for all 23 exact versions. The [dependency source audit](DEPENDENCY-LICENSE-AUDIT.md) records this evidence and the target-specific qualification. These lookups do not replace a dedicated scanner, continuous monitoring, legal review or license clearance.

## PR #12 native binary package checks

GitHub Actions run [42355539029](https://github.com/bconnell/NodeCaliper/actions/runs/42355539029) passed both native OS jobs for PR #12. The jobs tested generated merge candidate `2684a2e5982428fd5df3bd096f756d11c09aeaea`, whose parents are base `bd1b5eee28d3268e2826543eb907a5b5188d9a84` and PR head `aa880b5d45fc2d4263855f16622f8316a09259d8`; the candidate tree is `6e00847f87514403933999c5d8fc013b9809a357`.

The GitHub-hosted Ubuntu 24.04 x86_64 job (job `128352706846`) passed formatting, warning-denied Clippy, the release build, 95 unit tests, 12 CLI integration tests and 5 text-quality tests. Its 84-entry source archive contained all 41 third-party license files and had SHA-256 `64348e1a73c6250e3b85c9860b9c4bc32b3408d997a0abf2a0014310348e17db`. The native Linux TAR.GZ smoke package contained 50 files, including all 41 third-party license files, and had SHA-256 `c6bacc87f25fabdbed5c56e9b734dbce24112c6e0f95966188d04352b4767907`.

The GitHub-hosted Windows x64 / PowerShell 5.1 job (job `128352918388`) passed formatting, warning-denied Clippy, the release build, 98 unit tests, 12 CLI integration tests and 5 text-quality tests. Extracted-source tests, offline installation and installed-executable positive and negative smokes passed. Its 84-file source archive contained all 41 third-party license files, was 124,471 bytes, and had SHA-256 `0B7D89806C5192204AB32A2525509B2895639C818C8FD33F822969397E6482EC`. The native Windows ZIP smoke package contained 50 files, including all 41 third-party license files, and had SHA-256 `0f5c4f7382d0e3bafec9f9977a295254da4b0525ef36b4e6cabc118d59b2835c`.

On PR branch code head `3d64e7ed05d8fc01bc47044901938fa66929f317`, the focused local command `python -m unittest discover -s tests -p test_package_binary.py` passed all 9 tests in 0.511 seconds. It used only synthetic package fixtures under the existing repository `target` directory and left no worktree changes after cleanup. This is focused Python archive-helper evidence; it does not include the Rust suite, release build, or full local gate.

These are hosted Windows and Linux user-space results for the identified merge candidate. They do not establish the local full gate on this candidate, bare-metal Linux behavior, physical-host installation, or a published release. The local gate was not run because the available physical memory was below its 1 GiB preflight. The generated packages are validation outputs only; no package was uploaded or published. Third-party license clearance and older Linux baseline support remain unresolved.

The PR #12 diff from `bd1b5ee` to `aa880b5` also received complete source-review coverage with zero candidate findings. This was source review, not SAST, a dedicated secret or dependency scan, or executable security testing. The separately documented model/runtime path-replacement race remains open.

### PR #12 release-directory redirection follow-up

Source review found that a reparse point at `target/check/release` could redirect the package gate to a different executable outside its build directory. The package validator now rejects a linked release directory and verifies that the resolved executable remains inside the regular Cargo release directory before launch. Regression `test_release_directory_link_cannot_redirect_executable_launch` checks that the redirected executable is never invoked. The local Windows run of the focused Python suite passed 9 tests and skipped this symlink case because the account lacked symlink-creation privilege; no local pass is claimed for that case.

GitHub Actions run [42361470630](https://github.com/bconnell/NodeCaliper/actions/runs/42361470630) passed both platform jobs for generated merge candidate `4214311ed6751381efeb10cfe26d8540431188f7`, with parents base `bd1b5eee28d3268e2826543eb907a5b5188d9a84` and PR head `37ed3ee1c8a664c7fe71e5ceca06fb1123066511`. Its tree is `0eb7f8b426f04207a3b53fc6266ec5d5967999ea`, identical to the PR head tree.

The hosted Ubuntu 24.04 x86_64 job `128370585018` passed formatting, warning-denied Clippy, release builds, 95 unit tests, 12 CLI integration tests, 5 text-quality tests, and all 10 focused Python package tests. The FIFO nonblocking and Linux `PR_SET_NO_NEW_PRIVS` regressions passed in both the checkout and extracted-source test runs. Source archive `nodecaliper-0.1.0.crate` contained 84 entries and all 41 third-party license files; SHA-256 `2d6179780d4cb30b63f9266d51135c9a3d2f1bfa968df503ee37dedcd82bc32b`. The Linux TAR.GZ smoke package contained 50 files and all 41 license files; SHA-256 `ce26b743a77ac47108ff0ade969eae668015c3b41d3b22c61da75897ca86d902`.

The hosted Windows x64 / PowerShell 5.1 job `128370784884` passed formatting, warning-denied Clippy, release builds, 98 unit tests, 12 CLI integration tests, 5 text-quality tests, and all 10 focused Python package tests. The required Windows final-component reparse regression passed in both checkout and extracted-source runs. The Windows ZIP smoke package contained 50 files and all 41 license files; SHA-256 `99a827b0c37addbf99a5b371f57c64360f6b2d4ec46e85e795baa1da78acdcc9`.

These are hosted Windows and Linux user-space results on the exact package source tree, not the local full gate or bare-metal Linux evidence. The current local full gate remains unrun because available physical RAM was 654.84 MiB, below its 1 GiB guard. At the time run `42362029925` completed for head `dd7226b7cd3003dcf0e2b991793cb4e195fd626f`, PR #12 was still draft and unmerged; the generated validation packages were not uploaded or published.

### PR #12 documentation-only head follow-up

GitHub Actions run [42362029925](https://github.com/bconnell/NodeCaliper/actions/runs/42362029925) passed both native jobs for PR head `dd7226b7cd3003dcf0e2b991793cb4e195fd626f`, based on `bd1b5eee28d3268e2826543eb907a5b5188d9a84`. The follow-up changed validation documentation only; these results remain hosted-runner evidence for that exact head, not a local full-gate result.

The Ubuntu 24.04 x86_64 job `128372257955` passed the repository gate and package checks. It reported 95 Rust unit tests, 12 CLI integration tests and 5 text-quality tests passing in both checkout and extracted-source runs. The FIFO nonblocking-open regression passed in both Rust test runs. The 84-entry source archive contained all 41 third-party license files and had SHA-256 `e9deca5f5cd3c84d6165948aaf958ccf2f6fd077b00b0847731e7862ee66b91a`. The 50-file Linux validation package contained all 41 third-party license files and had SHA-256 `1ef4670687d63f60e9ff605ba7138b504d660f6ef8023dd1a13d8a69eea58db0`.

The Windows Server 2022 x64 / PowerShell 5.1 job `128372459899` passed the repository gate and package checks. It reported 98 Rust unit tests, 12 CLI integration tests and 5 text-quality tests passing in both checkout and extracted-source runs. `NODECALIPER_REQUIRE_WINDOWS_SYMLINK_TEST=1` was set; the final-component reparse regression and all 10 focused Python package tests passed. The 84-file source archive contained all 41 third-party license files, was 126,955 bytes, and had SHA-256 `D50DD3CDD85BD81DC13E778D77F149E428424846D2B7FA1974E8EA27F3DC95B8`. The 50-file Windows validation package contained all 41 third-party license files and had SHA-256 `70b1d43ba558622dd790de5c750020f55dc87f42bd2a1fab7fc1cf6f47e453e5`.

On local Windows, the default Python 3.13.15 interpreter ran `python -B tests/test_package_binary.py` against package sources at head `dd7226b7cd3003dcf0e2b991793cb4e195fd626f`: 10 tests in 0.578 seconds, 9 passed and the directory-symlink case skipped because the account lacked symlink-creation privilege. The synthetic fixtures were isolated under the existing `target/check` directory. This focused suite exited successfully; it is not the full Rust gate and the skipped symlink test is not local proof of that protection.

The same focused suite passed under the installed Python 3.10 interpreter: 10 tests in 0.469 seconds, 9 passed and the same directory-symlink case skipped. Both Python files also parse with Python 3.8 grammar when checked using Python 3.10's AST parser. A Python 3.8 runtime is not installed, so execution on the documented minimum remains unverified.

### Local Windows full-gate attempt — 2026-11-07

On local Windows PowerShell 5.1, scripts/check.ps1 was attempted on exact local documentation candidate a84dc878689c1e240b265b5c087cfc8745c637af. The fresh starting measurement was 1.18 GiB free physical RAM and 11.79 GiB commit headroom, with one Cargo job. Formatting, warning-denied Clippy, 98 unit tests, 12 CLI integration tests, 5 text-quality tests, the release build, executable positive and negative smokes, and source-archive inspection passed. The 84-entry source archive contained all 41 third-party license files and had SHA-256 E9EF716A0FE991EC81671666B5B31A4ADD67958CF6F132BB4CB365A3507C9FEC. The focused Python package suite ran 10 tests: 9 passed and the directory-symlink case skipped because this account lacks symlink-creation privilege.

At the package stage, scripts/check-package.ps1 stopped at its own 1 GiB free-physical-RAM guard before archive extraction and package smoke checks. scripts/check.ps1 exited 1. The local full gate was attempted but did not complete and is not a pass. A later low-cost follow-up reading on 2026-11-07 measured 0.975 GiB free physical RAM, still below the gate threshold. Hosted Windows/Linux results do not establish bare-metal Linux behavior, physical-host installation, real inference, signed or published distribution, older Linux baseline support, or third-party license clearance. No generated package was uploaded or published.

### PR #12 merge and post-merge verification — 2026-11-07

PR #12 merged into `main` as `a051f9a7e31edb21edc422cd806bf6de93f43247`, from validated head `33af196c87d34e325fe50334bc068ceb751ff404` and base `bd1b5eee28d3268e2826543eb907a5b5188d9a84`. The merged tree `032e541d3beb7163f4cc4cd5aac2dd8354916bda` exactly matches the validated PR head tree. GitHub Actions run [42405352650](https://github.com/bconnell/NodeCaliper/actions/runs/42405352650) passed the full Ubuntu 24.04 x86_64 and Windows Server 2022 x64 / PowerShell 5.1 repository and package-install gates on that exact head.

The package now includes the local documents linked from its README and notices. The new `test_packaged_markdown_links_resolve_within_package` regression verifies that local Markdown links resolve within the staged package. After merge, local `main` at the merge commit ran `python -B -m unittest discover -s tests -p test_package_binary.py`: 11 tests, 10 passed and the directory-symlink case skipped because this Windows account lacks symlink-creation privilege. The hosted Windows gate requires and passes that assertion; the local skip is not evidence for it.

The local full Windows gate remains incomplete. A prior pre-build attempt in this sequence was on docs candidate `eec9c130975035bcdf8d41c0c7796fc079ce3bab`; the 1 GiB physical-memory guard stopped before build after readings of 0.956 and 0.946 GiB. This is not a full local-gate pass. The exact candidate did pass the hosted native Windows and Linux gates. No validation archive was published or signed.

### Post-merge main Windows full-gate attempt — 2026-11-07

On clean `main` at exact revision `5b8446c86556bf558b1d354524198c5138b0399e` (tree `6063133b9af768c816654e154c0622e36bb38372`), the full check was run through native Windows PowerShell 5.1. The starting capacity was 1.20 GiB free physical RAM, 8.53 GiB commit headroom, and 85.8 GiB free disk, with no Cargo or Rust compiler process. The 11 Python archive-regression tests reported 10 passed and one skipped because Windows did not grant directory-symlink creation. Formatting, warning-denied Clippy, all 98 unit tests, all 12 CLI integration tests, all 5 text-quality tests, the release build, two positive GGUF smokes, and four negative controls passed. The package sub-gate then stopped at its 1 GiB available-physical-RAM guard with 0.91 GiB free. It exited before source-package creation, extraction, installation, or package smokes; `target/check/native-packages` was absent. The full local gate is incomplete and is not a pass. No model or inference runtime was launched.

On clean `main` at exact revision `aa7e70755c1d097d6fa08543913c422ce636c631` (tree `a164693b32da67cef8e24b81270fe819b2fe94b3`), `scripts/check.ps1` was retried through native Windows PowerShell 5.1. It exited 1 at the required 1 GiB available-physical-RAM preflight with 0.67 GiB free physical RAM, 8.51 GiB commit headroom, and 86.4 GiB free disk space; no Cargo or Rust compiler process was active. No formatting, Cargo, test, build, packaging, or executable-smoke stage ran. This is an environment-blocked attempt, not a local gate pass. The subsequent `926d6beb6a846d00ff0b37012584aae0e066f1d6` change is documentation-only; the full gate has not been rerun on that exact documentation revision.

An earlier clean-main attempt on `c307fca4578777c66ed25b5e3fee7319a32afdcb` (tree `c3313c103d884b86bafe99fce07ac32fcf17451c`) also exited 1 at the same preflight. Later readings were 0.87 GiB and 0.52 GiB free physical RAM; commit headroom was 5.12 GiB and free disk space was 86.6 GiB. No test stage ran. The full local gate remains incomplete.

### Latest local Windows preflight and focused package suite 2026-11-07

On clean, synchronized `main` at exact revision `0f461868cd99852e44842d9557272aa5f092b0e6` (tree `4b9d942673ab3f4a8b99bea14f2b0ffbf7de41aa`), the native PowerShell 5.1 command `powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\scripts\check.ps1` exited 1 at the initial physical-RAM guard. The starting measurement was 740110336 bytes (0.69 GiB), below the required 1 GiB. The wrapper stopped before Git/Rust identification, Cargo, test execution, build, or packaging. Afterward the checkout remained clean and synchronized, no Cargo or Rust compiler process remained, and free physical RAM measured 634122240 bytes. This invocation is a resource-blocked preflight, not a local gate pass.

The bounded Python package archive suite was then run separately on this exact checkout with `CARGO_TARGET_DIR` scoped to the existing ordinary `target/check` directory: `python.exe -B -m unittest discover -s tests -p test_package_binary.py`. It ran 11 tests: 10 passed and the directory-symlink case was skipped because Windows did not grant symlink-creation privilege. The synthetic temporary fixtures were removed. This focused helper-suite result does not replace Rust tests or complete the local package extraction, installation, and executable-smoke gate; it does not prove the skipped local Windows symlink protection. The full local gate remains incomplete.

### Windows quick CLI demonstration 2026-11-07

The four commands in [the quick demonstration](DEMO.md) were rerun against the Windows release executable produced by the full local gate on exact source candidate `9bd354079508c84d66f74b25c9307e467a9413d3` (tree `c403c99a80bd46903db1e0b056d11c3593075232`). Its SHA-256 was `BA77DE8658E9CB6167E88C6A138CBDE6796B4DE8E8966C9AE448D5DB5C73B049`. Current `main` is documentation-only commit `c970f34cca6b8761a74e4c9cbfc9f835b6c8c457`; the tracked `Cargo.toml`, `Cargo.lock`, `src/`, `tests/`, and `scripts/` have no diff from the tested source candidate. `--version` reported NodeCaliper 0.1.0; `inspect --json` parsed as schema 1 `hardware_snapshot`; `evaluate --model-bytes 4294967296 --json` parsed as `memory_budget_estimate` with `inference_verified=false`; and `cpu-probe --iterations 10000 --json` parsed as `cpu_integer_probe` with `inference_benchmark=false`. Host-specific inspection data stayed in process memory and was not saved or published. No model or inference runtime was opened. This verifies the short Windows CLI demonstration against current source code; the full local source-package gate and real-inference acceptance remain incomplete.

### Earlier local Windows full-gate attempt 9bd3540

On clean, synchronized `main` at exact revision `9bd354079508c84d66f74b25c9307e467a9413d3` (tree `c403c99a80bd46903db1e0b056d11c3593075232`), `scripts/check.ps1` ran through native Windows PowerShell 5.1. Immediately before invocation, free physical RAM was 1132040192 bytes, commit headroom was 9009954816 bytes, free disk was 89971232768 bytes, and no Cargo or Rust compiler process was active. The gate reported Windows 10 Home x64 and Rust/Cargo 1.96.0. Its focused Python archive suite ran 11 tests: 10 passed and the directory-symlink case was skipped because Windows did not grant symlink-creation privilege. Formatting, warning-denied Clippy, all 98 unit tests, all 12 CLI integration tests, all 5 text-quality tests and the release build passed. Two positive GGUF executable controls and four negative controls also passed.

The package subgate stopped at `scripts/check-package.ps1:34`, which requires at least 1 GiB of available physical RAM. The full wrapper exited 1 before source-package creation, extraction, installation or package smokes. A post-run reading was 969777152 bytes of free physical RAM, and `target/check/native-packages` did not exist. This is substantial local Windows evidence for the executable candidate, but the complete local release gate remains incomplete. No inference runtime or model was launched.

### Current main package helper recheck 2026-11-07

On clean, synchronized `main` at exact revision `c0cef57030d55115759a28db970febfc442e3408` (tree `2270e8397757d9852d987d5157910164faf45934`), the focused Python archive regression `tests/test_package_binary.py` ran with `CARGO_TARGET_DIR` set to the repository's regular `target/check` directory. It ran 11 tests: 10 passed and the directory-symlink test was skipped because Windows did not grant symlink-creation privilege. This helper-suite result does not cover Rust tests, a release build, source-package creation, extraction, installation or installed-package smokes.

The complete `scripts/check.ps1` gate was not run on this candidate. Follow-up free-RAM samples varied above and below the script's 1 GiB threshold while a separate Rust build remained active, so the gate was held to avoid overlapping compiler workloads. No NodeCaliper Cargo build or inference process was started during those checks. The full local Windows gate remains incomplete. No model or runtime was opened.

### Latest local Windows full gate 8446834

On clean branch `docs/reconcile-release-evidence` at exact revision `84468347d6175008b534d47367905d11c08d6f0d` (tree `1a8250176660204d3b400b37663bf91f37f061e7`), the complete native Windows PowerShell 5.1 gate passed on Windows 10 Home x64 with Rust/Cargo 1.96.0. Before the run, free physical RAM was 1,972 MiB, commit headroom 10,709 MiB, free C: space 71.52 GiB, and no competing heavy build was active. The archive suite ran 11 tests: 10 passed and the directory-symlink case was skipped because Windows did not grant symlink-creation privilege. Formatting, warning-denied Clippy, all 98 unit tests, all 12 CLI integration tests, all 5 text-quality tests, the release build, synthetic positive and negative controls, extracted-source tests, offline installation and installed-executable smokes passed.

The native Windows validation ZIP contained 58 files, including all 41 third-party license files; it was 377,930 bytes with SHA-256 `8f52c62528bea99946bb34a20c53bfc6f2870089d12a34e55d369df30451c469`. The gate exited 0. This archive is a local validation artifact only; it was not published or signed. No model or inference runtime was launched.

## Remaining release evidence

Bare-metal Linux hardware and installation, execution of the Windows reparse-point test on the user's own machine, real inference with a suitable selected runtime/model pair, representative low-end and shared-GPU measurements, held-out local-first calibration, runtime privacy observation, legal/license clearance, signed distribution and release artifacts remain open. The repository has no published release. The MVP remains in development and is not release accepted.
