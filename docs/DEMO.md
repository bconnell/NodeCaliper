# Quick CLI demonstration

For the working local browser dashboard with live hardware, estimate and CPU probe controls, see [NodeCaliper GUI](GUI.md). The browser GUI is connected to the actual CLI and remains local to the machine.

This walkthrough shows NodeCaliper's current local capabilities without opening a model or starting an inference runtime. Use an already built or installed NodeCaliper executable. The repository does not currently publish prebuilt downloads or signed installers; see the [installation guide](INSTALLATION.md).

The four-command Windows smoke was rerun on 2026-11-08 against the existing local release executable. See the [exact validation evidence](VALIDATION.md#current-main-windows-quick-cli-demo-2026-11-08) for its hash, assertions, and limits.

Run these commands in PowerShell or a POSIX shell:

```text
nodecaliper --version
nodecaliper inspect --json
nodecaliper evaluate --model-bytes 4294967296 --json
nodecaliper cpu-probe --iterations 10000 --json
```

### Automated PowerShell demonstration

On Windows PowerShell 5.1 or later, after building or installing NodeCaliper, run the checked-in demonstration from the repository root with an explicit executable path:

```powershell
.\scripts\demo.ps1 -ExecutablePath '.\target\check\release\nodecaliper.exe'
```

Use the actual location of your NodeCaliper executable if it differs. This script does **not** build, download, install, run a model, modify files or require privileged configuration. It performs hardware inspection, a synthetic 4 GiB budget estimate and a bounded 10,000-iteration integer CPU probe, validates their JSON claims and prints a single small JSON receipt. The receipt intentionally excludes individual adapter names, model paths, machine identifiers and raw hardware readings. The full Windows release gate invokes this exact script automatically, so reviewers do not need to perform a separate manual test to establish that the demo path works on the validated CI candidate.

A passing receipt demonstrates the CLI contract, **not** model compatibility, inference performance, calibration or verified GPU fit. It does not provide a privacy guarantee for any separately selected external runtime.

### Automated Linux demonstration

On Linux x86_64, after the executable is built or installed, the same verification and privacy-safe receipt can be produced without privileged setup:

```sh
sh scripts/demo.sh ./target/check/release/nodecaliper
```

Provide an explicit path to an existing executable. This script uses Python 3 to validate JSON and prints a receipt with the same fields as the Windows version; it does not build, install, download, run inference, or write reports. The Linux release gate invokes it automatically. Neither receipt is a real inference measurement.

The commands run locally and print JSON results:

- `inspect` reports a point-in-time hardware snapshot. Review the output before sharing it because hardware and adapter details can identify the machine.
- `evaluate` uses a supplied 4 GiB size value to show the provisional memory-budget estimate. It does not open a model or verify compatibility or fit.
- `cpu-probe` runs a bounded integer-loop measurement. It is not an AI inference benchmark.

This demo does not select or launch a model runtime, download files, measure model latency or throughput, verify GPU allocation, calibrate estimates, or inspect network activity. A real `llama-bench` run requires explicit local runtime and GGUF paths and must pass the documented resource preflight. Do not treat the estimate or CPU probe as proof that a model will run.
