# NodeCaliper Local GUI

This is a functional, locally served graphical interface backed by the native NodeCaliper executable. It does not simulate measurements, upload data, or launch an inference runtime.

## Launch on Windows

From the NodeCaliper repository root in Windows PowerShell 5.1 or newer:

    .\scripts\launch-gui.ps1

The launcher first reuses an existing release executable in target/check/release or target/release, or a packaged executable beside the launcher. If no executable exists, it checks verified physical, virtual and commit memory plus disk headroom. Only when all required values exceed the documented 1 GiB floor will it attempt a serialized, locked Rust release build. It never silently bypasses the resource checks.

To use an existing binary explicitly:

    .\scripts\launch-gui.ps1 -ExecutablePath 'C:\Path\to\nodecaliper.exe'

The server prints the private loopback address, and the browser opens automatically. Press Ctrl+C in the owning console to shut it down.

## Launch on Linux

Run the validated executable with the standard-library Python bridge:

    python3 -B scripts/gui.py --executable ./target/check/release/nodecaliper

From the root of an extracted NodeCaliper native package, run:

    python3 -B scripts/gui.py

The packaged executable is automatically discovered beside the scripts directory. No dependencies outside Python 3.8+ and the existing NodeCaliper binary are required.

## Live functionality

The GUI invokes exactly three existing NodeCaliper CLI commands:

- Hardware inspection. It displays the OS-reported logical processors, available physical memory and GPU adapter observations.
- Model size assessment. It compares entered model bytes, runtime overhead and reserved headroom with available physical RAM, clearly marking the result as an estimate rather than measured model fit.
- CPU diagnostic. It invokes the bounded integer probe and displays the measured time and checksum, explicitly distinguishing it from AI inference.

It does not load GGUF weights, start an external runtime, download a model, measure GPU allocations or claim verified runtime compatibility. Those remain separate engineering activities.

## Security and privacy

The server binds exclusively to 127.0.0.1 with an OS-assigned port. It only serves the checked-in HTML, CSS and JavaScript, and has no external scripts, network clients or telemetry. API actions require the exact local Host and Origin, a random session token, a bounded JSON payload and explicit allowlisted parameters. Commands use fixed argument vectors without shell expansion, with timeouts and output-size limits. Hardware details are visible to the owner in the local browser, so review screenshots or JSON before public sharing.

The local server handles browser asset and API requests independently, sends nonpersistent HTTP responses, and admits only one NodeCaliper measurement command at a time. If another measurement is running, the API returns a clear `429` busy response instead of launching a competing child. This prevents an idle browser connection from blocking all controls while keeping native workloads serialized. The interface does not need a persistent HTTP connection to function.

The native Windows and Linux release gates run `test_gui.py` using the exact built release executable. Tests exercise real local HTTP routes through that executable, browser-style persistent socket handling, concurrent asset requests, admission control, request authorization, and negative input controls. These prove server and CLI operation, not full pixel-level browser usability or physical GPU-model performance. A screenshot produced with synthetic fixtures is not evidence of a physical host's performance.
