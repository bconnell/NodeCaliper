# Controlled local inference measurement Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add a bounded, opt-in `llama-bench` path that measures local GGUF prompt and generation performance while preserving process ownership and privacy limits.

**Architecture:** Add one backend module for request validation, output parsing, and measurement; keep CLI parsing, dispatch, and serialization in the existing modules. Launch a single explicitly selected local runtime with fixed arguments, bounded output/time, platform process-group cleanup, and OS working-set observation.

**Tech Stack:** Rust 2021, standard library, new `serde_json` and `ctrlc` dependencies, Windows PowerShell 5.1 validation gate, Linux process APIs behind `cfg`.

**Spec:** `docs/superpowers/specs/2026-10-25-controlled-inference-design.md`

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
- `pub fn run(request: &Request, available_memory: Option<u64>) -> Result<ResultReport, &'static str>` preflights before spawn, runs one fixed `llama-bench` command, and returns only parsed report data.
- `pub struct ResultReport` combines the request's safe numeric settings and model length with parsed metrics, elapsed wall time, and explicitly sourced working-set measurement.
- Child uses `-m`, `-p`, `-n`, `-r`, `-t`, `-ngl`, `-o json`, and `--no-warmup`; it receives no remote-model arguments.

- [ ] Add harmless local fake-runtime integration cases for the exact argument vector, success JSON, invalid runtime/model files and GGUF headers, insufficient/unknown memory, nonzero exit, output overflow, timeout, Ctrl-C, and process cleanup.
- [ ] Run those cases and confirm failures are caused by the absent runner behaviors.
- [ ] Add `ctrlc`; implement regular-file and GGUF-header checks, checked size-plus-overhead-plus-reserve preflight, fixed child arguments, known HF token environment removal, 1 MiB draining capture, 25 ms polling, wall time, Windows high-water working-set query, Linux `VmHWM` sampling, and timeout/overflow/Ctrl-C process-group termination and reaping.
- [ ] Connect CLI dispatch to the runner and JSON/text output.
- [ ] Run focused process tests, all Rust tests serially, formatting, and Clippy.
- [ ] Commit runner.

### Task 4: User contract and release gate

**Files:**
- Modify: `README.md`, `docs/ARCHITECTURE.md`, `docs/ROADMAP.md`, `docs/RELEASE_ACCEPTANCE.md`, `docs/VALIDATION.md`, `scripts/check.ps1`, `scripts/check.sh`
- Test: `tests/cli_integration.rs`

- [ ] Add production executable integration tests for refusal on unknown/low memory and no path leakage; keep the normal test path independent from any installed runtime or model.
- [ ] Run focused tests and observe the missing acceptance behavior.
- [ ] Document the exact command, controls, timing/memory semantics, runtime trust boundary, GPU-layer opt-in, and still-unimplemented calibration/privacy requirements.
- [ ] Extend both local gates with only deterministic synthetic cases; preserve serial bounded execution and fail-closed resource checks.
- [ ] Run the native PowerShell 5.1 gate on the exact clean candidate after a fresh resource reading; run Linux only if a native toolchain is available and safely provisioned in the existing environment.
- [ ] Security-diff scan, inspect final branch/tree, integrate the coherent validated slice into `main`, and retire only proven merged refs.
