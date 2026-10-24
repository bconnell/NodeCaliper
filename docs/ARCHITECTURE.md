# Architecture

The initial implementation is one small Rust binary with no runtime dependencies beyond native operating-system interfaces.

* cli: validate complete command inputs, mutually exclusive modes, and bounded numeric controls.
* hardware: capture supported OS and logical CPU facts. On Linux parse /proc/meminfo with strict units and overflow checks; on Windows call GlobalMemoryStatusEx.
* model: inspect an explicitly selected, regular GGUF model file through an exact 24-byte read and untrusted little-endian header parsing. This is identification only, not complete format validation.
* assessment: calculate model-file-size-plus-overhead-plus-reserve using checked integer arithmetic. An unknown memory observation yields an unverified result.
* probe: run a short, deterministic, CPU-only integer workload. It must not be called an inference benchmark.
* output: emit a documented v1 JSON result or readable text. No local model paths, hostnames, usernames, secrets, or model contents are serialized.

The binary does not currently interact with GPU APIs, execute third-party backends, modify machine settings, or perform an active network privacy inspection. Its model probe reads fixed-size bytes only; it does not deserialize unbounded metadata or execute model content.

The model-size estimate is a lower-detail heuristic. Size on disk is not identical to actual runtime memory use; activation/KV cache, mmap behavior, quantization, runtime allocations, paging, kernel accounting, and competing processes can affect feasibility. The reserve is an explicit assumption rather than a measured guarantee.

Proposed extensions must preserve stable versioned results and require separate runtime, resource and failure tests before becoming supported public capabilities.
