# Installation and validation packages

NodeCaliper does not currently publish prebuilt downloads, signed installers or an operating-system package. The repository gate builds a local Windows or Linux archive, verifies its notices and file hashes, extracts it into the ignored Cargo target directory, and runs bounded executable smokes. The archive remains in `target/check/native-packages/`; a hosted Actions run does not upload or retain it as a workflow artifact, and its temporary runner files are discarded after the job.

The archive contains the NodeCaliper executable, README, every locally linked guidance and validation document, the project license, third-party notices, every tracked third-party license file, build provenance and a SHA-256 manifest. Local Markdown links in the included documents resolve within the archive. It does not contain a runtime, model, installer, auto-updater or telemetry component.

## Build and verify an archive

Use the repository's complete platform gate from a clean checkout. It uses one Cargo build job and requires at least 1 GiB each of free disk space, available physical memory and memory-commit headroom before native compilation. Use the currently verified Rust/Cargo 1.96.0 toolchain; the manifest's Rust 1.74 minimum has not been independently verified.

On Windows x64, open Windows PowerShell 5.1 or newer at the repository root and run:

```powershell
.\scripts\check.ps1
```

On Linux x86_64, run:

```sh
sh scripts/check.sh
```

Both gates require Python 3.8 or newer for standard-library-only fixture and archive checks. On success, each prints the exact archive path and SHA-256. It also leaves the archive and its `.sha256` sidecar under `target/check/native-packages/`. The gate extracts that exact archive to a temporary directory beneath `target/check`, verifies every manifest entry, checks the version and bounded JSON commands, and confirms that an invalid GGUF header is rejected.

## Run a locally generated archive

Use the exact archive path printed by the gate. These commands do not change `PATH`, install a service, access model files or invoke an inference runtime.

Windows PowerShell:

```powershell
$archive = Get-Item -LiteralPath '.\target\check\native-packages\run-<id>\nodecaliper-<version>-x86_64-pc-windows-msvc.zip'
$container = Join-Path $env:LOCALAPPDATA 'Programs\NodeCaliper'
$packageRoot = Join-Path $container ([IO.Path]::GetFileNameWithoutExtension($archive.Name))
if (Test-Path -LiteralPath $packageRoot) { throw 'That package version already exists at the destination.' }
$null = New-Item -ItemType Directory -Path $container -Force
Expand-Archive -LiteralPath $archive.FullName -DestinationPath $container
$exe = Join-Path $packageRoot 'nodecaliper.exe'
& $exe --version
& $exe inspect --json
```

Replace `<id>` and `<version>` with the values in the printed archive path. Review the inspection output before sharing it; it includes local CPU and adapter details.

Linux:

```sh
archive='target/check/native-packages/run-<id>/nodecaliper-<version>-x86_64-unknown-linux-gnu.tar.gz'
prefix="$HOME/.local/opt/nodecaliper"
package_root="$prefix/$(basename "$archive" .tar.gz)"
test ! -e "$package_root"
test ! -L "$package_root"
mkdir -p "$prefix"
tar -xzf "$archive" -C "$prefix"
"$package_root/nodecaliper" --version
"$package_root/nodecaliper" inspect --json
```

Replace `<id>` and `<version>` with the values in the printed archive path. The Linux artifact targets x86_64 GNU/Linux and is built on the Ubuntu 24.04 hosted runner. Other distributions, older glibc baselines, musl, physical-host installation and bare-metal hardware are not established by that runner result.

The inspection command reports hardware details locally. Treat its JSON as potentially identifying information before copying or publishing it. NodeCaliper does not upload the report.

## Current distribution boundary

These archives are validation outputs, not a release channel. Their existence does not clear third-party license compatibility, establish a legal review, provide a signature or attest reproducible compiler output. The release-acceptance document records unresolved license and platform questions. Do not treat a local or hosted gate archive as an approved public release.
