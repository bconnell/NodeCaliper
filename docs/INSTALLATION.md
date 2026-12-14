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

## Read-only build preflight

The source-install command in the README does not perform the repository gate's resource checks. From the repository root, run the block for your platform before starting a manual Cargo build. Continue only when every required resource value is at least 1 GiB and the architecture is x64; if a value is missing or cannot be queried, stop. These are point-in-time minimum floors, not a guarantee that a build will fit, and other processes can change the available headroom.

Windows PowerShell 5.1 or newer:

```powershell
$os = Get-CimInstance -ClassName Win32_OperatingSystem
$memory = Get-CimInstance -ClassName Win32_PerfFormattedData_PerfOS_Memory
$drive = Get-PSDrive -Name (Get-Location).Drive.Name
[pscustomobject]@{
    AvailablePhysicalGiB = [math]::Round($os.FreePhysicalMemory / 1MB, 2)
    AvailableVirtualGiB = [math]::Round($os.FreeVirtualMemory / 1MB, 2)
    CommitHeadroomGiB = [math]::Round(($memory.CommitLimit - $memory.CommittedBytes) / 1GB, 2)
    RepositoryDriveFreeGiB = [math]::Round($drive.Free / 1GB, 2)
    ProcessArchitecture = $env:PROCESSOR_ARCHITECTURE
}
```

Require physical memory, virtual memory, commit headroom, and repository-drive space to each show at least `1.00` GiB; require `AMD64` architecture. The repository gate also fails closed when any of those values cannot be verified.

Linux:

```sh
printf 'Architecture: '
uname -m
awk '
  /^MemAvailable:/ { available = $2 }
  /^CommitLimit:/ { limit = $2 }
  /^Committed_AS:/ { committed = $2 }
  END {
    if (available == "" || limit == "" || committed == "" || limit < committed) {
      print "Cannot verify available memory and commit headroom." > "/dev/stderr"
      exit 1
    }
    printf "Available memory: %.2f GiB\nCommit headroom: %.2f GiB\n", available / 1048576, (limit - committed) / 1048576
  }
' /proc/meminfo
df -Pk . | awk 'NR == 2 { printf "Repository filesystem free: %.2f GiB\n", $4 / 1048576 }'
```

Require `x86_64` architecture, at least `1.00` GiB of available memory, at least `1.00` GiB of commit headroom, and at least `1.00` GiB free on the repository filesystem. The repository gate checks these same capacity floors before it starts compilation and uses one Cargo job.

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

## Generated artifact disk accounting

The repository provides a **read-only** accounting command for the generated `target/` and `out/` directories. It is designed to distinguish build accumulation from source files, without repeating unsafe cleanup attempts or traversing unrelated personal directories.

On Windows PowerShell 5.1 or later, from the repository root:

```powershell
python -B scripts/artifact_inventory.py
```

On Linux:

```sh
python3 -B scripts/artifact_inventory.py
```

The result is one small JSON object containing file counts, directory counts and **logical file bytes** for each artifact root, plus counts of skipped links or reparse points and unreadable entries. It does not print individual file names or absolute host paths, and it does **not** delete or change anything. Windows and Linux tests verify its behavior on disposable fixtures.

The accounting intentionally ignores source code, Git history, and directories outside `target/` and `out/`. It does not measure actual filesystem allocation or free disk capacity. A partial result is not a zero-byte result. This tool is not a deletion authorization; retain active builds, unique evidence, and unpublished work. Large footprint alone does not justify cleanup.

## Run the included local browser interface

Validated local native packages include a functional HTML/CSS/JavaScript GUI and a standard-library Python bridge in scripts/gui.py. On Windows PowerShell, from the extracted package root, launch the existing binary with:

    .\scripts\launch-gui.ps1

On Linux, from that root:

    python3 -B scripts/gui.py

Only the local hardware inspection, estimated memory budget and bounded integer CPU diagnostic are available from this GUI. It does not provide verified real inference or automated model installation. See [GUI details](GUI.md).

## Current distribution boundary

These archives are validation outputs, not a release channel. Their existence does not clear third-party license compatibility, establish a legal review, provide a signature or attest reproducible compiler output. The release-acceptance document records unresolved license and platform questions. Do not treat a local or hosted gate archive as an approved public release.
