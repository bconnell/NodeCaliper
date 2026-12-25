# NodeCaliper

**Understand local AI resource estimates before committing time or hardware.**

NodeCaliper is an MPL-2.0-licensed, hardware-aware local AI assessment and benchmarking toolkit designed to make model feasibility and inference performance measurable, reproducible, and understandable across hardware classes, from affordable computers to powerful workstations. The current CLI combines system and GPU observations, bounded GGUF inspection, explicit-assumption resource estimates, and an opt-in adapter for a user-selected local `llama-bench` run. It complements inference runtimes and does not require a cloud account.

**Current maturity: early development.** The command set provides hardware inspection, a size-based memory-budget estimate, a bounded CPU integer microbenchmark, read-only GGUF inspection and structure checks, and an opt-in local `llama-bench` adapter. NodeCaliper does not load models itself; the opt-in adapter passes the selected GGUF file to the explicitly selected runtime, which handles model loading. The benchmark validation uses synthetic child processes; a real runtime/model pair has not been run as release evidence. NodeCaliper does not verify model compatibility, weight integrity or model fit, measure the benchmark runtime's GPU allocations, calibrate predictions, or observe runtime network activity.

The broader design includes larger model targets and high-end and multi-GPU systems. Representative measurements, cross-class calibration, and multi-GPU scaling validation for those targets remain future work.

## What you can do

* Inspect OS, architecture, logical processor count, available physical memory and an OS-reported GPU adapter inventory where supported.
* Compare a supplied model file size against a configurable physical-memory budget.
* Run a short, intentionally bounded integer CPU diagnostic.
* Recognize a little-endian GGUF v2/v3 file header through a bounded 24-byte read.
* Discover selected GGUF metadata identifiers, including architecture and model file type, through an optional size-limited read-only scan.
* Check bounded GGUF metadata and tensor-table structure, supported tensor encodings, offsets, sizes, and file extents without reading tensor payloads.
* Run a bounded, opt-in local benchmark through an explicitly selected `llama-bench` executable; runtime and model behavior still require validation with a real pair.
* Obtain stable, versioned JSON output for scripts.

The application does not bundle an inference engine, weights, web UI or telemetry client. It uses Rust dependencies for JSON parsing, cancellation and platform process management.

## Install from source

NodeCaliper currently provides source-install instructions, not a signed prebuilt binary or operating-system installer. `Cargo.toml` declares Rust 1.74 as the minimum, but the platform gates recorded here used Rust 1.96.0; Rust 1.74 itself has not been verified. From a cloned checkout, install Rust and Cargo, then run this command from the repository root on Windows or Linux:

    cargo install --path . --locked --jobs 1

This command compiles a separate release executable and does not run the repository's resource preflight. Before building on a constrained host, run the [read-only build preflight](docs/INSTALLATION.md#read-only-build-preflight) from the repository root. Stop if any required value is unavailable or below the documented 1 GiB floor. The complete local gates repeat their resource checks before compilation and use one Cargo job; see [validation gates](docs/VALIDATION.md).

Cargo places the executable in `%USERPROFILE%\.cargo\bin` on Windows or `~/.cargo/bin` on Linux. Add that directory to `PATH`, then verify the installation and try the local hardware and estimate commands:

    nodecaliper --version
    nodecaliper inspect --json
    nodecaliper evaluate --model-bytes 4294967296 --json

The example estimate uses a supplied byte count; it does not inspect a model or verify that a runtime can load it.

The complete platform check also builds a validation-only native archive, verifies its license files and hashes, extracts it, and launches the packaged executable. Local gate archives remain under the ignored `target/check/native-packages/` directory. GitHub Actions does not upload or retain them as workflow artifacts. See [installation and package details](docs/INSTALLATION.md).

## Local graphical interface

NodeCaliper now includes a **functional local browser GUI** backed directly by its native CLI. From Windows PowerShell 5.1 in the repository root, launch it with:

    .\scripts\launch-gui.ps1

The launcher uses an existing release binary where possible. If a build is required, it applies the memory, commit and disk preflight before compiling serially. The GUI opens a private loopback browser session for actual hardware inspection, model-size memory assessment, CPU diagnostics, and explicit read-only GGUF header, metadata and tensor-structure inspection. It requires Python 3.8+ but no cloud account, telemetry, bundled model or inference runtime. See [GUI usage, security, and test scope](docs/GUI.md). A native validation package includes the same GUI files and launch script. **The GUI does not perform or claim real model inference.**

For a short, reproducible walkthrough of hardware inspection, a size estimate, and a bounded CPU probe, see the [quick CLI demo](docs/DEMO.md). It also includes a privacy-safe Windows PowerShell 5.1 demonstration that runs against an existing executable, validates the JSON claims, and emits a short receipt without printing identifying hardware details. The Windows release gate runs the same demonstration automatically. A corresponding Linux shell demonstration is also exercised by the Linux release gate. Neither establishes real inference.

## Platform validation status

| Target | Verified | Still unverified |
| --- | --- | --- |
| Windows x64 | Source revision `7fa386625e3eb79cd67d1dae758a6f61cc52a9aa` passed the full native Windows x64 / PowerShell 5.1 gate, including formatting, warning-denied Clippy, 105 unit, 12 CLI and 5 text-quality tests, package verification, offline installation and installed-executable smokes ([exact evidence](docs/VALIDATION.md#native-windows-x64-full-gate-on-exact-main-2026-11-08)). The hosted Windows x64 / PowerShell 5.1 gate also passed with 105 unit, 12 CLI and 5 text-quality tests and package/install checks on exact-main revision `9bee92b03e6e51ce42dbe64fb9911d486be79878` ([run 42551342595](https://github.com/bconnell/NodeCaliper/actions/runs/42551342595)). | Rust 1.74 itself has not been verified; signed installer or prebuilt release binary. |
| Linux x86_64 | The hosted Ubuntu 24.04 x86_64 gate passed with 102 unit, 12 CLI and 5 text-quality tests, release/package checks and an installed native-package smoke on exact-main revision `9bee92b03e6e51ce42dbe64fb9911d486be79878` ([run 42551342595](https://github.com/bconnell/NodeCaliper/actions/runs/42551342595)). | Rust 1.74 itself has not been verified; bare-metal Linux validation, installation on a physical Linux host, supported older Linux baselines, and broader driver/GPU behavior. |

Windows has native local and hosted-runner evidence. The hosted Ubuntu result demonstrates Linux user-space and filesystem behavior, not bare-metal Linux hardware behavior. Exact gate scope, test counts and candidate identities are in [validation evidence](docs/VALIDATION.md).

An earlier gate passed on Ubuntu WSL2 using an ext4 worktree; that is historical WSL2 evidence, distinct from hosted Linux and bare-metal Linux.

PR #16 merged at `0f34508f028bd53b1e7fd363c3e07923a9201002` with fail-closed physical-memory, commit-headroom and selected-filesystem checks before benchmark launch. The latest hosted Windows and Ubuntu gates, including package installation and installed-package checks, passed on exact-main revision `9bee92b03e6e51ce42dbe64fb9911d486be79878` in [run 42551342595](https://github.com/bconnell/NodeCaliper/actions/runs/42551342595). The Linux selected-file filesystem fix and the separate model-file replacement limitation are described in [validation evidence](docs/VALIDATION.md).

## Runtime and model support matrix

This describes the adapter contract, not a claim that a particular runtime and model combination has been proven compatible.

| Scope | Current behavior | Evidence and limitation |
| --- | --- | --- |
| Runtime | One explicitly selected local `llama-bench` executable; fixed arguments and JSON output; no download or installation. | No specific `llama-bench` build has been independently validated with a real run. |
| Model | One explicitly selected, nonempty regular GGUF file; the benchmark checks its GGUF header before launch. | Supported architectures and quantizations are delegated to the runtime and are not certified. Weight integrity, authenticity, runtime compatibility and model fit are not established. |
| Hardware | CPU threads default to 1 and are bounded to 64. GPU offload is opt-in; requested layers default to 0 and are bounded to 256. | A layer request does not prove GPU use. Runtime GPU allocations and integrated/shared-GPU fit are not measured. |
| Reported measurements | Prompt and generation rates with per-run samples and variability, process elapsed time, runtime build identifiers, and process peak working set with its source when available. | Token rates exclude tokenization and sampling. Linux samples `VmHWM` every 25 ms; Windows reports the process high-water working set. Neither measures all GPU memory. |
| Execution bounds | Prompt tokens 1–1024; generated tokens 1–256; repetitions 1–5; timeout 1–300 seconds; at most 1 MiB captured from each output stream; one owned benchmark child. | The preflight compares available physical memory and OS commit headroom with model size plus 512 MiB overhead and a 1024 MiB reserve. It also requires at least 1 GiB free on each selected model and runtime filesystem. Fresh admission is repeated before spawn, and observed physical and commit reserves are sampled during execution. They are estimates and sampled safeguards, not a hard process-memory cap or a guarantee that the runtime will fit. |
| Permissions and privacy | The selected program runs with NodeCaliper's current OS identity and permissions. The child starts with a restricted allowlist of OS lookup, temporary-path, locale and GPU visibility settings; arbitrary inherited variables are not copied. Linux applies `PR_SET_NO_NEW_PRIVS` before exec. | The runtime is not sandboxed and its network access is not restricted. This is not an offline or privacy guarantee. |
| Validation | Parser and process-control tests use synthetic child processes; Windows x64 and hosted Ubuntu 24.04 x86_64 platform evidence is listed above. | No real runtime/model pair has been measured. Bare-metal Linux hardware behavior and a specific runtime/model support claim remain unverified. |

## Build and run

Use Rust/Cargo 1.96.0 and rustfmt for the currently verified toolchain. Windows and Linux use the same Cargo command interface; see [validation evidence](docs/VALIDATION.md) for the proof scope on each platform.

    cargo build --release --locked
    cargo run -- inspect
    cargo run -- evaluate --model-bytes 4294967296 --json
    cargo run -- cpu-probe --iterations 100000
    cargo run -- model-header --file /path/to/model.gguf --json
    cargo run -- model-summary --file /path/to/model.gguf --json
    cargo run -- model-validate --file /path/to/model.gguf --json
    cargo run --release -- benchmark --runtime /path/to/llama-bench --model-file /path/to/model.gguf --json

The `/path/to/...` strings above are placeholders. Replace them with paths that exist on your machine; in PowerShell, use native Windows paths such as `C:\Models\model.gguf` and `C:\Tools\llama-bench.exe`, and quote any path containing spaces.

To use an actual local file's size rather than supplying a byte count:

    cargo run -- evaluate --model-file /path/to/model.gguf --json

The evaluate command reads file metadata only. The model-header command reads exactly 24 bytes and recognizes supported little-endian GGUF header versions. The model-summary command traverses at most 1 MiB of the metadata prefix and at most 128 entries, returning an explicit incomplete status if it cannot finish. It reports only whitelisted architecture identifiers, numeric file types, and declared versus scanned metadata counts; arbitrary names and descriptions are never included.

The model-validate command checks all declared metadata entries and tensor-table records within fixed limits: 64 MiB of input traversal, 65,536 metadata entries and tensors, 1,024-byte metadata keys, 4 MiB total metadata-key bytes, 64-byte tensor names, 4 MiB total tensor-name bytes, 1 MiB maximum alignment, and 1,000,000 items per array. Metadata keys must be ASCII, tensor names must be UTF-8, and all scalar or array metadata string values are validated as UTF-8 while streaming through a fixed-size buffer. String contents are not retained or interpreted. The command checks supported GGML type layouts, positive dimensions, quantized row sizes, aligned offsets, overflow, overlapping tensor extents, and extents against the selected file length. Unknown or removed tensor type IDs are rejected. It does not read tensor payload bytes, verify their contents, validate every metadata key's meaning, establish model authenticity or compatibility, or predict whether an inference runtime will fit. Its JSON reports `structure_validated: true` only after the bounded structural checks complete, while `tensor_payloads_read`, `contents_validated`, and `runtime_compatibility_verified` remain false.

These inspection commands do not load a model. The filename extension does not imply support for its contents. An available-memory result is only a point-in-time operating-system estimate.

The Windows and POSIX release-check scripts require Python 3.8 or newer for bounded fixtures and native package validation. They use only the Python standard library and install no Python packages.

The benchmark command runs only after you explicitly select a local `llama-bench` executable and GGUF file. It uses fixed arguments, defaults to one CPU thread and zero GPU offload layers, accepts at most 1024 prompt tokens, 256 generated tokens, 5 repetitions, 64 threads, 256 requested GPU layers and 300 seconds, and captures at most 1 MiB from each output stream. It never installs a runtime or downloads a model. Before launch, it compares available physical memory and OS commit headroom with model file size + 512 MiB overhead + 1024 MiB reserve, and requires at least 1 GiB of free space on both selected file systems. The fresh preflight is repeated before launch, and the owned runtime is stopped if periodic physical or commit memory observations fall below the 1 GiB reserve or become unavailable. Samples can miss brief peaks; these checks do not impose a hard memory cap or prove the runtime will fit. See the upstream [`llama-bench` output and timing documentation](https://github.com/ggml-org/llama.cpp/blob/master/tools/llama-bench/README.md).

NodeCaliper resolves the selected runtime path before checking and launching it. On Windows, select the `.exe` file directly.

`llama-bench` prompt-processing and token-generation rates exclude tokenization and sampling; reported process wall time includes runtime startup and benchmark execution. Process working-set measurements may omit GPU allocations. GPU offload is opt-in, and requested layer count does not establish that a GPU was used or that an integrated/shared-memory GPU has enough capacity. No model compatibility check, calibration, or network monitoring is performed.

The selected executable is third-party code running with NodeCaliper's existing process permissions and can access resources available to that process. On Linux, the benchmark child sets `PR_SET_NO_NEW_PRIVS` before exec; the runtime does not start if the kernel cannot set this flag. This prevents set-user-ID/set-group-ID bits and file capabilities from granting additional privileges through exec. It does not remove privileges already held by NodeCaliper or sandbox the runtime. NodeCaliper clears the inherited environment and retains only an explicit allowlist of OS lookup, locale, temporary-path and GPU visibility variables. This does not prevent access to credentials in files or other resources. Use only a runtime you trust; this command does not establish offline or privacy safety.

The size assessment defaults to 512 MiB of estimated runtime overhead and a 1024 MiB reserve. Both are adjustable. These are provisional assumptions, not validated per-model requirements. A result of within_estimated_budget is not a promise that the model will run.

Run the complete local quality gate:

    sh scripts/check.sh

On Windows PowerShell 5.1 and later:

    .\scripts\check.ps1

See [validation](docs/VALIDATION.md) for what the gates prove, and the platform testing still needed.

The benchmark preflight does not pin the model file through launch. The final check reopens the model, compares the parsed header and length to preflight and refuses observed changes. The runtime opens the selected path later, so a same-header/same-size replacement, payload edit or path change after the check can still make it load different bytes than NodeCaliper estimated.

## Platform behavior

Linux reads MemTotal and MemAvailable from /proc/meminfo. Windows uses GlobalMemoryStatusEx. Unknown or inaccessible memory data is reported as unavailable, never inferred from installed memory alone. CPU information uses Rust's available_parallelism, which can be restricted by process scheduling limits.

GPU inventory uses DXGI on Windows and bounded DRM sysfs reads on Linux. Windows reports adapter descriptions, vendor/device IDs and DXGI dedicated-video, dedicated-system and shared-system capacities. The shared-system value is the maximum system memory the adapter may consume; it is not free memory. Linux reports DRM adapter IDs and a bounded product name when available. For AMDGPU, it also reports driver-provided VRAM, visible-VRAM and GTT capacity/use counters; other driver values remain unknown. Inventory enumerates as many adapters as the operating system and available memory permit, without a fixed count ceiling. Display names remain limited to 128 characters and each Linux attribute read to 256 bytes. Missing, inaccessible or malformed fields remain `null`; the inventory status says `complete`, `partial` or `unavailable`.

These observations describe adapters and driver-wide memory accounting. They do not classify an adapter as integrated or discrete, establish what a selected runtime can use, measure memory allocated by that runtime, or show that a model fits. Requested benchmark GPU layers remain a separate setting. Inventory is collected locally for the requested report; adapter names and vendor/device IDs can identify hardware, but NodeCaliper does not transmit them. It omits adapter LUIDs, PnP paths and serial numbers.

The core is written to compile on supported Rust targets, but OS-specific release support must be demonstrated by actual native builds and runtime tests before release claims.

## Project direction

NodeCaliper is intended to become a practical, independently verifiable local AI capability assessment toolkit. Windows has native full-gate and hosted-runner evidence; Linux has a passing hosted Ubuntu 24.04 x86_64 gate. The latest hosted gates passed on exact-main revision `9bee92b03e6e51ce42dbe64fb9911d486be79878` ([run 42551342595](https://github.com/bconnell/NodeCaliper/actions/runs/42551342595)). Bare-metal Linux validation and installation on a physical Linux host remain open, along with real runtime/model acceptance, representative low-end/shared-GPU measurements, and uncertainty-aware predictions evaluated on held-out hardware.

See [model format support](docs/MODEL_FORMATS.md), [release acceptance](docs/RELEASE_ACCEPTANCE.md), [roadmap](docs/ROADMAP.md), [architecture](docs/ARCHITECTURE.md), [privacy verification design](docs/PRIVACY_VERIFICATION.md), [security](SECURITY.md), and [contributing](CONTRIBUTING.md).

## License

NodeCaliper is licensed under [Mozilla Public License 2.0](LICENSE). Third-party models and inference runtimes retain their own licenses.
