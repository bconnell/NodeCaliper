# Controlled local inference measurement Implementation Plan

*Historical implementation checklist. Completed items refer to their exact candidates; one native Linux-host check remains open. Current Linux evidence is recorded in [VALIDATION.md](../VALIDATION.md).*

**Goal:** Add a bounded, opt-in `llama-bench` path that measures local GGUF prompt and generation performance while preserving process ownership and privacy limits.

**Architecture:** Add one backend module for request validation, output parsing, and measurement; keep CLI parsing, dispatch, and serialization in the existing modules. Launch a single explicitly selected local runtime with fixed arguments, bounded output/time, platform process-group cleanup, and OS working-set observation.

**Tech Stack:** Rust 2021, standard library, new `serde_json` and `ctrlc` dependencies, Windows PowerShell 5.1 validation gate, Linux process APIs behind `cfg`.

**Spec:** `docs/design/controlled-inference.md`

## Global Constraints

- No runtime/model download, install, persistent prompt, or raw runtime output.
- One child benchmark at a time; default to one CPU thread and zero GPU layers.
- Maximum prompt 1024 tokens, generation 256 tokens, repetitions 5, threads 64, GPU layers 256, timeout 300 seconds, and 1 MiB per captured stream.
- Require a local regular runtime file and local regular GGUF model file.
- Keep model paths, runtime paths, arbitrary runtime strings, and generated text out of result JSON.
- Label memory preflight and benchmark timing scopes; never imply compatibility, total GPU memory, or offline privacy guarantees.
- Do not claim Linux native validation from WSL or shell syntax checks.

## Review Focus

- Runtime emits malformed or oversized JSON: capped drain plus bounded parser rejects it without echoing content.
- Runtime exits before memory sampling or reports mismatched test rows: partial or failed status remains explicit; no invented metrics.
- Runtime exceeds timeout or ignores termination: owned process group is killed and reaped.
- A model path or private runtime path appears in diagnostics: errors and reports contain only fixed messages and safe numeric fields.
- Available RAM is unknown or below the estimate: runner abstains before spawning the runtime.

---

### Task 1: CLI request and preflight

**Files:**
- Modify: `src/cli.rs`, `src/main.rs`
- Test: `src/cli.rs`

**Interfaces:**
- `Command::Benchmark { runtime: PathBuf, model: PathBuf, prompt_tokens: u64, generation_tokens: u64, repetitions: u64, threads: u64, gpu_layers: u64, timeout_seconds: u64, json: bool }`
- New verb `benchmark` requires `--runtime` and `--model-file`; expose the spec defaults and finite maxima.

- [x] Add parser tests for valid defaults, maxima (including 256 GPU layers), missing required paths, duplicates, unsupported flags, zero values, and values above bounds.
- [x] Run focused CLI tests and confirm new tests fail for the missing command/flags.
- [x] Implement the bounded request parser and dispatch point without launching a process.
- [x] Run focused CLI tests and `cargo fmt --all -- --check`.
- [x] Commit the CLI contract.

### Task 2: Runtime JSON contract

**Files:**
- Modify: `Cargo.toml`, `Cargo.lock`
- Create: `src/benchmark.rs`
- Modify: `src/main.rs` (module declaration only)
- Test: `src/benchmark.rs`

**Interfaces:**
- `pub struct Request` carries validated paths and finite benchmark controls.
- `pub struct Metrics` carries the runtime build commit and prompt/generation rates and timing samples; it retains no arbitrary runtime strings.
- `pub fn parse_llama_bench_json(bytes: &[u8], request: &Request) -> Result<Metrics, &'static str>` accepts exactly the requested prompt and generation rows.

- [x] Add valid, missing-row, duplicate-row, wrong-count, malformed, oversized, and unsafe-string JSON tests; assert runtime/model paths and raw strings are not retained.
- [x] Run focused tests and observe the expected missing API failure before implementation.
- [x] Add `serde_json`, implement strict field validation, finite numeric checks, row matching, and safe build-commit extraction.
- [x] Run focused tests and inspect the parsed metrics.
- [x] Commit the parser contract.

### Task 3: Bounded owned-process runner

**Files:**
- Create: `src/benchmark_process.rs`
- Modify: `src/benchmark.rs`, `src/main.rs`, `src/output.rs`
- Test: `src/benchmark.rs`, `tests/cli_integration.rs`

**Interfaces:**
- `pub fn run(request: &Request, available_memory: Option<u64>, available_commit: Option<u64>) -> Result<ResultReport, &'static str>` preflights before spawn, runs one fixed `llama-bench` command, and returns only parsed report data.
- `pub struct ResultReport` combines the request's safe numeric settings and model length with parsed metrics, elapsed wall time, and explicitly sourced working-set measurement.
- Child uses `-m`, `-p`, `-n`, `-r`, `-t`, `-ngl`, `-o json`, and `--no-warmup`; it receives no remote-model arguments.

- [x] Add synthetic local child-process tests for fixed arguments, successful report parsing, invalid files/headers and memory preflight, nonzero exit, output overflow, timeout, cancellation, cleanup, environment-token removal and report redaction. Add a production executable test for path-redacted refusal without launching an inference runtime.
- [x] Run focused process tests and the complete Rust suite serially; the exact Windows gate result is recorded under Task 4.
- [x] Add `ctrlc`; implement regular-file and GGUF-header checks, checked size-plus-overhead-plus-reserve preflight, fixed child arguments, known HF token environment removal, 1 MiB draining capture, 25 ms polling, wall time, Windows high-water working-set query, Linux `VmHWM` sampling, and timeout/overflow/cancellation termination of the owned child and process group/Job Object.
- [x] Connect CLI dispatch to the runner and JSON/text output.
- [x] Run all Rust tests serially, formatting, and Clippy.
- [x] Commit the runner (`4bbeb33`) and the final report-qualification fix (`00e8abe`).
- [x] Close the Windows launch-order gap by creating the child suspended, assigning it to the owned Job Object, and only then resuming its primary thread; add a deterministic marker-file regression test.
- [x] Bound pipe-reader joins to one second and return a fixed error when inherited handles remain open; add a synthetic blocked-reader regression and document that detached Unix descendants can escape process-group cleanup.
- [x] Bound direct-child termination polling to one second, report cleanup failure with a fixed message, and add a synthetic live-child timeout regression.
- [x] Reset cancellation before registering the Ctrl-C handler so a cancellation arriving during setup is retained; add a regression for the registration race.
- [x] Re-run all targets serially and Clippy after the pipe-drain and cancellation fixes; the focused regressions, 64 unit tests, 9 CLI integration tests, 3 text-quality tests (76 total), formatting, and Clippy passed on the Windows checkout. This source content was committed as `580350601bc261bfeca7e32d35bc1dee92f9c4a2`.

### Task 4: User contract and release gate

**Files:**
- Modify: `README.md`, `docs/ARCHITECTURE.md`, `docs/ROADMAP.md`, `docs/RELEASE_ACCEPTANCE.md`, `docs/VALIDATION.md`, `scripts/check.ps1`, `scripts/check.sh`
- Test: `tests/cli_integration.rs`

- [x] Add a production executable integration case for path-redacted refusal without launching a runtime; unit tests cover unknown and insufficient-memory preflight.
- [x] Run the complete serial Rust suite, including the path-redaction integration, memory-preflight boundaries and synthetic process cases.
- [x] Document the command, controls, timing/memory semantics, runtime trust boundary, GPU-layer opt-in, and remaining calibration/privacy requirements.
- [x] Confirm both local scripts run the all-target test suite serially with one Cargo build job; tests use only synthetic child processes and do not invoke an installed model runtime.
- [x] Run `scripts/check.ps1` under Windows PowerShell 5.1 on clean candidate `00e8abe73c1eda22f7d3e17c14a0e0c5530f37a`; formatting, Clippy, 72 tests, release build, positive smoke, and three negative controls passed.
- [x] On the Windows launch-order fix candidate, run formatting, Clippy with warnings denied, all-target tests serially, a locked release build, and the release executable smoke under Windows PowerShell 5.1. The smoke covered inspect/evaluate/CPU probe, GGUF summary redaction, and three negative controls.
- [x] Run the complete native Windows `scripts/check.ps1` gate on a later exact code candidate with the 1 GiB preflight met. Exact candidate `84ab9aa0cbebbcaf211b92e347e96449b2907a3c` passed Windows PowerShell 5.1 and the full WSL2 Linux wrapper; evidence and resource snapshots are in `docs/VALIDATION.md`. An earlier attempt stopped at the configured resource preflight; a later exact-candidate pass superseded it for this gate.
- [ ] Run native bare-metal Linux validation when an authorized host is available. Hosted Ubuntu and WSL2 results do not establish bare-metal hardware evidence.
- [x] Complete the historical security diff scan from `4e8c02e` through `4bbeb332`; it reported four low-severity process-control findings on that historical candidate. The bounded cleanup, suspended Windows launch, and cancellation-order corrections were directly tested and are present in `5803506`.
- [x] Independently review the exact corrective range `4bbeb332..5803506` across all seven changed files; no additional actionable issue was identified. The independent architecture review also found no actionable issue.
- [x] Supersede the partial follow-up workbench scan `1a7a9d2f-1d9b-4f1c-81fb-d7c9347956ed` for current-source coverage. Its `4bbeb332..5803506` code range is an ancestor of the complete whole-repository scan at `39ed19c`; the later Linux privilege-boundary diff scan `837b5392-e35a-43d7-a165-82ea78664fac` covers the subsequent mitigation. The old scan artifact itself remains partial and is not represented as completed.
- [x] Fast-forward the validated slice into local `main` at `580350601bc261bfeca7e32d35bc1dee92f9c4a2`, verify it is an ancestor, and delete the merged local feature branch. `origin/main` remains at `4e8c02e`; no remote update was made.

### Follow-up: benchmark resource preflight

- Require the estimated model + overhead + reserve to fit both available physical memory and system-wide commit headroom.
- Require at least 1 GiB free on each selected model/runtime filesystem and report only the minimum available bytes, without disclosing either path.
- Keep the preflight explicitly point-in-time and separate from a hard runtime memory limit; fail closed when commit or disk measurements are unavailable.
- Add regression coverage for exact boundaries, missing measurements and report fields. Local full-gate execution remains subject to the repository's 1 GiB physical-RAM, commit and disk checks.
