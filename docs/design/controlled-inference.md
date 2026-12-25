# Controlled local inference measurement

## Intent

Add one opt-in, reproducible real-inference measurement path for people assessing a local GGUF model on hardware they already own. The first adapter uses a user-selected `llama.cpp` `llama-bench` executable. NodeCaliper will not install a runtime, download a model, or start a benchmark during ordinary inspection.

## Goals

- Run exactly one locally selected benchmark process against one existing local GGUF file.
- Bound prompt and generation sizes, repetitions, CPU threads, elapsed time, and captured output.
- Default to CPU-only and one thread. GPU offload requires an explicit positive layer count.
- Reap the owned process on normal completion, timeout, output overflow, or Ctrl-C, using a process group on Unix and a kill-on-close Job Object on Windows.
- Report measured prompt and generation rates, per-run timing samples, total process wall time, and the highest observed process working set with its measurement method.
- Parse the runtime's JSON as untrusted input, accept only the exact requested prompt/generation rows, and omit runtime/model paths, raw output, arbitrary model strings, and generated text from reports.
- Refuse to launch when the size-plus-overhead-plus-reserve estimate exceeds available physical memory or system-wide commit headroom, when either selected filesystem has less than 1 GiB free, or when any resource measurement is unavailable. Repeat fresh admission before launch and periodically sample the physical/commit reserve during operation. These are sampled safeguards, never a hard runtime memory guarantee.

## Non-goals

- Bundling, downloading, updating, or redistributing `llama.cpp` or model weights.
- Claiming that a model is generally compatible because one benchmark completed.
- Treating benchmark throughput as end-user response latency. `llama-bench` documents that its timings exclude tokenization and sampling; process wall time includes model initialization and the full benchmark.
- Measuring GPU memory as part of process working set, auditing runtime network behavior, or claiming offline/private execution.
- Fitting a predictor or claiming calibration accuracy. The report is a local measured sample that may later support a consented, privacy-reviewed calibration set.

## Approaches considered

1. **`llama.cpp` `llama-bench` adapter (selected).** It already measures GGUF prompt-processing and generation cases and emits structured JSON with samples. NodeCaliper can invoke it with a local `--model` path and fixed bounded options. Its timing scope is narrower than a complete interactive response, so output and documentation must preserve that distinction.
2. **`llama.cpp` server or CLI adapter.** This could measure a real request and first-response latency, but it adds a local HTTP protocol or text/timing log parser, server readiness handling, and more process-state surface. Defer until the smaller benchmark contract is validated.
3. **Generic executable adapter.** This would appear flexible but has no shared meaning for arguments, timing, memory, model selection, or network behavior. It cannot provide trustworthy comparable results, so it is rejected.

## Constraints and implementation decisions

- Keep the existing Rust CLI and Windows/Linux target intent. Add `serde_json` only to safely parse the bounded external JSON document and `ctrlc` to forward cancellation into process cleanup; do not add a runtime SDK.
- Require explicit `--runtime PATH` and `--model-file PATH`; both must resolve to existing regular files. Build the child argument list internally. Do not expose arbitrary child arguments or any Hugging Face/URL option.
- Defaults: 64 prompt tokens, 32 generated tokens, one repetition, one CPU thread, zero GPU layers, 120-second timeout, 512 MiB estimated overhead, and 1024 MiB reserve. Enforce these ranges: prompt 1..=1024, generation 1..=256, repetitions 1..=5, threads 1..=64, GPU layers 0..=256, and timeout 1..=300 seconds.
- Capture at most 1 MiB from each output stream and drain excess data while terminating the process. Clear inherited environment variables except the explicit non-credential OS lookup, temporary-path, locale and GPU visibility allowlist. The selected executable still runs with the user's OS permissions; this feature does not sandbox it or block all network access.
- Windows reports the OS process high-water working set. Linux reports the greatest `VmHWM` value observed while polling `/proc/<pid>/status` every 25 ms; if unavailable, report null and an explicit unknown source. Neither value includes all driver-managed GPU memory.
- JSON uses a new versioned `inference_benchmark` kind. Include only fixed safe fields, validated numeric measurements, runtime build commit when it matches a bounded hexadecimal form, and explicit measurement limits. Never echo raw runtime output or paths.

## Acceptance

- Parser tests reject missing, duplicated, mismatched, malformed, non-finite, or incomplete runtime result rows and pass valid two-row data with samples.
- CLI tests cover duplicate/unsupported options and boundary values; runner tests cover invalid files, invalid GGUF headers, and insufficient-memory abstention before spawn.
- Process tests use a harmless local fake runtime to prove fixed arguments, bounded output, timeout termination, and cleanup; no model or third-party runtime is launched by tests.
- The repository's native Windows PowerShell gate passes on the exact clean candidate, including release executable smoke checks and negative controls.
- Linux runtime evidence remains separate. WSL, syntax-only checks, and cross-compilation do not establish native Linux support.
- A real inference result remains unverified until a user-selected local runtime and model are available and explicitly used.
