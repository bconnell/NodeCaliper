# Architecture

The initial implementation is one small Rust binary with no runtime dependencies beyond native operating-system interfaces.

* cli: validate complete command inputs, mutually exclusive modes, and bounded numeric controls.
* hardware: capture supported OS and logical CPU facts. On Linux parse /proc/meminfo with strict units and overflow checks; on Windows call GlobalMemoryStatusEx.
* model: inspect an explicitly selected, regular GGUF model file through an exact 24-byte read and untrusted little-endian header parsing. This is identification only, not complete format validation.
* model_metadata: optional bounded GGUF metadata traversal with an explicit maximum 1 MiB prefix and 128 entries, selected architecture identifier, numeric file-type observation and incomplete-scan status. Arrays, sizes, offsets and UTF-8 strings are checked before allocation or skipping; arbitrary model text is never included in output.
* assessment: calculate model-file-size-plus-overhead-plus-reserve using checked integer arithmetic. An unknown memory observation yields an unverified result.
* probe: run a short, deterministic, CPU-only integer workload. It must not be called an inference benchmark.
* output: emit a documented v1 JSON result or readable text. No local model paths, hostnames, usernames, secrets, or model contents are serialized.

The binary does not currently interact with GPU APIs, execute third-party backends, modify machine settings, or perform an active network privacy inspection. The fixed-size model-header probe reads exactly 24 bytes. The separate model-summary probe traverses a bounded metadata prefix, consuming known value types in fixed-size chunks and stopping if the declared bytes are truncated. It never executes model content or reads tensor weights by design.

The model-size estimate is a lower-detail heuristic. Size on disk is not identical to actual runtime memory use; activation/KV cache, mmap behavior, quantization, runtime allocations, paging, kernel accounting, and competing processes can affect feasibility. The reserve is an explicit assumption rather than a measured guarantee.

Proposed extensions must preserve stable versioned results and require separate runtime, resource and failure tests before becoming supported public capabilities.
