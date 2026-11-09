# Quick CLI demonstration

This walkthrough shows NodeCaliper's current local capabilities without opening a model or starting an inference runtime. Use an already built or installed NodeCaliper executable. The repository does not currently publish prebuilt downloads or signed installers; see the [installation guide](INSTALLATION.md).

The four-command Windows smoke was rerun on 2026-11-08 against the existing local release executable. See the [exact validation evidence](VALIDATION.md#current-main-windows-quick-cli-demo-2026-11-08) for its hash, assertions, and limits.

Run these commands in PowerShell or a POSIX shell:

```text
nodecaliper --version
nodecaliper inspect --json
nodecaliper evaluate --model-bytes 4294967296 --json
nodecaliper cpu-probe --iterations 10000 --json
```

The commands run locally and print JSON results:

- `inspect` reports a point-in-time hardware snapshot. Review the output before sharing it because hardware and adapter details can identify the machine.
- `evaluate` uses a supplied 4 GiB size value to show the provisional memory-budget estimate. It does not open a model or verify compatibility or fit.
- `cpu-probe` runs a bounded integer-loop measurement. It is not an AI inference benchmark.

This demo does not select or launch a model runtime, download files, measure model latency or throughput, verify GPU allocation, calibrate estimates, or inspect network activity. A real `llama-bench` run requires explicit local runtime and GGUF paths and must pass the documented resource preflight. Do not treat the estimate or CPU probe as proof that a model will run.
