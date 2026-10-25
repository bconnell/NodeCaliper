# NodeCaliper

**Measure what your computer can support before committing resources to local AI.**

NodeCaliper is a native Rust command-line tool for people and organizations evaluating AI workloads on hardware they already own. Its focus is modest computers, observable resource budgets, and practical decision-making without requiring a cloud account.

**Current maturity: early development.** The present command set provides hardware inspection, a size-based memory-budget estimate, and a bounded CPU integer microbenchmark. It does not load models, benchmark inference throughput, install runtimes, or audit external software's network activity. It does not verify model compatibility. Those capabilities are planned and must earn their own implementation evidence.

## What you can do

* Inspect OS, architecture, logical processor count and available physical memory where supported.
* Compare a supplied model file size against a configurable physical-memory budget.
* Run a short, intentionally bounded integer CPU diagnostic.
* Recognize a little-endian GGUF v2/v3 file header through a bounded 24-byte read.
* Discover selected GGUF metadata identifiers, including architecture and model file type, through an optional size-limited read-only scan. Large or unsupported metadata may produce a partial report; no tensor data is validated.
* Obtain stable, versioned JSON output for scripts.

The application does not bundle an inference engine, weights, web UI or telemetry client. Its current core has no third-party Rust dependencies.

## Build and run

Install a supported Rust toolchain (Rust 1.74 or newer, including Cargo and rustfmt). On Windows and Linux:

    cargo build --release --locked
    cargo run -- inspect
    cargo run -- evaluate --model-bytes 4294967296 --json
    cargo run -- cpu-probe --iterations 100000
    cargo run -- model-header --file /path/to/model.gguf --json
    cargo run -- model-summary --file /path/to/model.gguf --json

To use an actual local file's size rather than supplying a byte count:

    cargo run -- evaluate --model-file /path/to/model.gguf --json

The evaluate command reads file metadata only. The model-header command separately reads exactly 24 bytes and recognizes supported little-endian GGUF header versions. The model-summary command traverses at most 1 MiB of the metadata prefix and at most 128 entries, returning an explicit incomplete status if it cannot finish. It reports only whitelisted architecture identifiers, numeric file types, and declared versus scanned metadata counts; arbitrary names and descriptions are never included. None of these commands load weights, validate the complete format, or check that inference will work. The filename extension does not imply support for its contents. An available-memory result is only a point-in-time operating-system estimate.

The size assessment defaults to 512 MiB of estimated runtime overhead and a 1024 MiB reserve. Both are adjustable. These are provisional assumptions, not validated per-model requirements. A result of within_estimated_budget is not a promise that the model will run.

Run the complete local quality gate:

    sh scripts/check.sh

On Windows PowerShell 5.1 and later:

    .\scripts\check.ps1

See [validation](docs/VALIDATION.md) for what the gates prove, and the platform testing still needed.

## Platform behavior

Linux reads MemTotal and MemAvailable from /proc/meminfo. Windows uses GlobalMemoryStatusEx. Unknown or inaccessible memory data is reported as unavailable, never inferred from installed memory alone. CPU information uses Rust's available_parallelism, which can be restricted by process scheduling limits.

The core is written to compile on supported Rust targets, but OS-specific release support must be demonstrated by actual native builds and runtime tests before release claims.

## Project direction

NodeCaliper is intended to become a practical, independently verifiable local AI capability assessment toolkit. Future work includes validating selected model metadata formats, inference runtime adapters, controlled real inference benchmarks, repeatable reports, and uncertainty-aware predictions.

See [model format support](docs/MODEL_FORMATS.md), [release acceptance](docs/RELEASE_ACCEPTANCE.md), [roadmap](docs/ROADMAP.md), [architecture](docs/ARCHITECTURE.md), [privacy verification design](docs/PRIVACY_VERIFICATION.md), [security](SECURITY.md), and [contributing](CONTRIBUTING.md).

## License

NodeCaliper is licensed under [Mozilla Public License 2.0](LICENSE). Third-party models and inference runtimes retain their own licenses.
