# Architecture

The implementation is one small Rust binary using bounded Rust crates and native operating-system interfaces. The optional benchmark adapter starts one explicitly selected external runtime process.

* cli: validate complete command inputs, mutually exclusive modes, and bounded numeric controls.
* hardware: capture supported OS and logical CPU facts. On Linux parse /proc/meminfo with strict units and overflow checks; on Windows call GlobalMemoryStatusEx.
* model: inspect an explicitly selected, regular GGUF model file through an exact 24-byte read and untrusted little-endian header parsing. This is identification only, not complete format validation.
* model_metadata: optional bounded GGUF metadata traversal with an explicit maximum 1 MiB prefix and 128 entries, selected architecture identifier, numeric file-type observation and incomplete-scan status. Arrays, sizes, offsets and UTF-8 strings are checked before allocation or skipping; arbitrary model text is never included in output.
* assessment: calculate model-file-size-plus-overhead-plus-reserve using checked integer arithmetic. An unknown memory observation yields an unverified result.
* probe: run a short, deterministic, CPU-only integer workload. It must not be called an inference benchmark.
* benchmark: after explicit local runtime and GGUF selection, launch one fixed `llama-bench` argument set with stdin closed, known Hugging Face token variables removed, 1 MiB per-stream capture, a bounded timeout, and cancellation. Windows creates the child suspended, assigns it to a kill-on-close Job Object, then resumes its primary thread so user code cannot run before containment; Unix uses a new process group. Termination cleanup polls the direct child for up to one second; pipe readers share a separate one-second drain deadline. A Unix descendant that deliberately leaves the process group can outlive NodeCaliper or keep an inherited pipe open; the bounded waits prevent an indefinite CLI wait in those paths but cannot guarantee cleanup of that escaped process. Parsed output retains only requested dimensions, finite measurements, bounded samples and hexadecimal build provenance.
* output: emit a documented v1 JSON result or readable text. No local model/runtime paths, hostnames, usernames, secrets, raw runtime strings, or model contents are serialized.

The benchmark command is the only path that executes a third-party backend, and it does so only after explicit selection. The child runs with the current user's permissions and is not sandboxed; removing three token variables does not remove other credentials or restrict file/network access. NodeCaliper does not modify machine settings or perform active network privacy inspection. It does not query GPU APIs: the report records requested offload layers but cannot confirm device use or measure dedicated/shared GPU allocations. Its physical-memory preflight uses model size plus fixed overhead and reserve, not a runtime-specific fit guarantee.

The fixed-size model-header probe reads exactly 24 bytes. The separate model-summary probe traverses a bounded metadata prefix, consuming known value types in fixed-size chunks and stopping if the declared bytes are truncated. It never executes model content or reads tensor weights by design.

The model-size estimate is a lower-detail heuristic. Size on disk is not identical to actual runtime memory use; activation/KV cache, mmap behavior, quantization, runtime allocations, paging, kernel accounting, and competing processes can affect feasibility. The reserve is an explicit assumption rather than a measured guarantee.

The benchmark adapter has synthetic process-control and report tests. A real runtime/model pair has not yet been executed as release evidence. `llama-bench` rates cover prompt processing and token generation but exclude tokenization and sampling; total process wall time includes runtime startup. No startup-only latency, application-level compatibility, or cross-machine calibration is inferred.

Proposed extensions must preserve stable versioned results and require separate runtime, resource and failure tests before becoming supported public capabilities.
