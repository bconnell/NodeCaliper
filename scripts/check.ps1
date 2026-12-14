# SPDX-License-Identifier: MPL-2.0
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$repoRoot = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$previousJobs = $env:CARGO_BUILD_JOBS
$previousTargetDirectory = $env:CARGO_TARGET_DIR
$previousEncodedRustFlags = $env:CARGO_ENCODED_RUSTFLAGS
Push-Location -LiteralPath $repoRoot
try {
    $driveName = (Get-Location).Drive.Name
    $drive = Get-PSDrive -Name $driveName -ErrorAction Stop
    if ($null -eq $drive.Free -or $drive.Free -lt 1GB) {
        throw 'At least 1 GiB of verified free disk space is required.'
    }
    $memory = Get-CimInstance -ClassName Win32_OperatingSystem -ErrorAction Stop
    if ($null -eq $memory.FreePhysicalMemory -or $memory.FreePhysicalMemory -lt 1048576) {
        throw 'At least 1 GiB of available physical RAM is required.'
    }
    if ($env:PROCESSOR_ARCHITECTURE -ne 'AMD64') {
        throw 'The Windows release gate requires an AMD64 process architecture.'
    }
    Write-Output ("Windows OS: {0}; version {1}; architecture {2}; process architecture {3}" -f $memory.Caption, $memory.Version, $memory.OSArchitecture, $env:PROCESSOR_ARCHITECTURE)
    if ($null -eq $memory.FreeVirtualMemory -or $memory.FreeVirtualMemory -lt 1048576) {
        throw 'At least 1 GiB of available virtual memory is required.'
    }
    $commit = Get-CimInstance -ClassName Win32_PerfFormattedData_PerfOS_Memory -ErrorAction Stop
    if ($null -eq $commit.CommitLimit -or $null -eq $commit.CommittedBytes -or
        $commit.CommitLimit -lt $commit.CommittedBytes -or
        ($commit.CommitLimit - $commit.CommittedBytes) -lt 1GB) {
        throw 'At least 1 GiB of verified memory commit headroom is required.'
    }
    $env:CARGO_BUILD_JOBS = '1'

    # Attribute passing gates only to the exact committed source.
    if (-not (Get-Command git -ErrorAction SilentlyContinue)) {
        throw 'Git is required to identify the source revision.'
    }
    $dirty = @(& git status --porcelain=v1 --untracked-files=all)
    if ($LASTEXITCODE -ne 0 -or $dirty.Count -ne 0) {
        throw 'Validation requires a clean Git checkout.'
    }
    $revision = (& git rev-parse --verify HEAD).Trim()
    if ($LASTEXITCODE -ne 0 -or $revision.Length -ne 40 -or
        $revision -match '[^0-9a-f]') {
        throw 'Cannot verify the exact Git revision.'
    }

    $targetDirectory = Join-Path $repoRoot 'target'
    if (-not (Test-Path -LiteralPath $targetDirectory -PathType Container)) {
        $null = New-Item -ItemType Directory -Path $targetDirectory -ErrorAction Stop
    }
    $targetInfo = Get-Item -LiteralPath $targetDirectory -ErrorAction Stop
    if (-not $targetInfo.PSIsContainer -or
        ($targetInfo.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) {
        throw 'Build target must be a non-reparse directory.'
    }

    $checkTargetDirectory = Join-Path $targetDirectory 'check'
    if (-not (Test-Path -LiteralPath $checkTargetDirectory -PathType Container)) {
        if (Test-Path -LiteralPath $checkTargetDirectory) {
            throw 'Isolated check target must be a directory.'
        }
        $null = New-Item -ItemType Directory -Path $checkTargetDirectory -ErrorAction Stop
    }
    $checkTargetInfo = Get-Item -LiteralPath $checkTargetDirectory -ErrorAction Stop
    if (-not $checkTargetInfo.PSIsContainer -or
        ($checkTargetInfo.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) {
        throw 'Isolated check target must be a non-reparse directory.'
    }
    $env:CARGO_TARGET_DIR = $checkTargetDirectory

    if (-not (Get-Command rustc -ErrorAction SilentlyContinue) -or
        -not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        throw 'Rust and Cargo are required for native validation.'
    }
    $pythonCommand = Get-Command python.exe -ErrorAction SilentlyContinue
    $pythonPrefix = @()
    if ($null -eq $pythonCommand) {
        $pythonCommand = Get-Command py.exe -ErrorAction SilentlyContinue
        $pythonPrefix = @('-3')
    }
    if ($null -eq $pythonCommand) {
        throw 'Python 3.8 or newer is required for bounded fixtures and native package validation.'
    }
    $pythonVersion = (& $pythonCommand.Source @pythonPrefix -c 'import sys; print(sys.version_info.major, sys.version_info.minor)').Trim()
    if ($LASTEXITCODE -ne 0 -or
        $pythonVersion -notmatch '^(?<major>[0-9]+) (?<minor>[0-9]+)$') {
        throw 'Cannot verify the Python version required for native package validation.'
    }
    if ([int]$Matches.major -ne 3 -or [int]$Matches.minor -lt 8) {
        throw 'Python 3.8 or newer is required for bounded fixtures and native package validation.'
    }
    $remapRustPathsScript = Join-Path $PSScriptRoot 'remap_rust_paths.py'
    $rustFlagsJsonOutput = @(& $pythonCommand.Source @pythonPrefix $remapRustPathsScript `
        --repo-root $repoRoot --format json)
    if ($LASTEXITCODE -ne 0 -or $rustFlagsJsonOutput.Count -ne 1) {
        throw 'Cannot prepare safe Rust path remapping flags.'
    }
    try {
        $rustFlagsDocument = ConvertFrom-Json -InputObject ([string]$rustFlagsJsonOutput[0])
    } catch {
        throw 'Cannot decode safe Rust path remapping flags.'
    }
    if ($null -eq $rustFlagsDocument -or
        $rustFlagsDocument.PSObject.Properties.Name -notcontains 'encoded_rustflags' -or
        $rustFlagsDocument.encoded_rustflags -isnot [string] -or
        $rustFlagsDocument.encoded_rustflags.Length -eq 0) {
        throw 'Cannot prepare safe Rust path remapping flags.'
    }
    $env:CARGO_ENCODED_RUSTFLAGS = $rustFlagsDocument.encoded_rustflags
    Write-Output "NodeCaliper source revision: $revision"
    $rustcDetails = @(& rustc -vV)
    if ($LASTEXITCODE -ne 0) { throw 'rustc identification failed.' }
    $rustcHost = @($rustcDetails | Where-Object { $_ -like 'host: *' })
    if ($rustcHost.Count -ne 1 -or $rustcHost[0] -ne 'host: x86_64-pc-windows-msvc') {
        throw 'The Windows release gate requires the x86_64-pc-windows-msvc Rust host.'
    }
    $rustcDetails
    & cargo --version
    if ($LASTEXITCODE -ne 0) { throw 'Cargo identification failed.' }
    & $pythonCommand.Source @pythonPrefix -B (Join-Path $repoRoot 'tests\test_package_binary.py')
    if ($LASTEXITCODE -ne 0) { throw 'Native package archive regression tests failed.' }
    & $pythonCommand.Source @pythonPrefix -B (Join-Path $repoRoot 'tests\test_artifact_inventory.py')
    if ($LASTEXITCODE -ne 0) { throw 'Read-only artifact inventory regression tests failed.' }

& cargo fmt --all -- --check
if ($LASTEXITCODE -ne 0) { throw 'cargo fmt failed.' }

& cargo clippy --all-targets --locked -- -D warnings
if ($LASTEXITCODE -ne 0) { throw 'cargo clippy failed.' }

& cargo test --all-targets --locked -- --test-threads=1
if ($LASTEXITCODE -ne 0) { throw 'cargo test failed.' }

& cargo build --release --locked
if ($LASTEXITCODE -ne 0) { throw 'cargo build --release failed.' }

$exe = Join-Path $checkTargetDirectory 'release\nodecaliper.exe'
if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) {
    throw 'Release executable does not exist.'
}

$inspectText = & $exe inspect --json
if ($LASTEXITCODE -ne 0) { throw 'Hardware inspection failed.' }
$inspect = $inspectText | ConvertFrom-Json
if ($inspect.schema_version -ne 1 -or $inspect.kind -ne 'hardware_snapshot') {
    throw 'Hardware JSON schema mismatch.'
}
$gpuInventory = $inspect.gpu_inventory
$gpuStatuses = @('complete', 'partial', 'unavailable')
$gpuProperties = @($gpuInventory.PSObject.Properties.Name)
$gpuAdapters = @($gpuInventory.adapters)
if ($null -eq $gpuInventory -or
    $gpuStatuses -notcontains $gpuInventory.status -or
    $gpuInventory.source -isnot [string] -or
    $gpuProperties -notcontains 'adapters' -or
        $inspect.claims.model_gpu_fit_verified -ne $false -or
    $inspect.claims.runtime_gpu_allocation_measured -ne $false) {
    throw 'GPU inventory schema or unverified-claim mismatch.'
}
foreach ($adapter in $gpuAdapters) {
    if (($null -ne $adapter.name -and
            ($adapter.name.Length -gt 128 -or $adapter.name -match '[\x00-\x1F\x7F]')) -or
        $adapter.PSObject.Properties.Name -contains 'adapter_luid' -or
        $adapter.PSObject.Properties.Name -contains 'pnp_instance_path' -or
        $adapter.PSObject.Properties.Name -contains 'serial_number') {
        throw 'GPU adapter name bound or privacy field mismatch.'
    }
}

$evaluationText = & $exe evaluate --model-bytes 1048576 --json
if ($LASTEXITCODE -ne 0) { throw 'Memory evaluation failed.' }
$evaluation = $evaluationText | ConvertFrom-Json
if ($evaluation.kind -ne 'memory_budget_estimate' -or $evaluation.inference_verified -ne $false) {
    throw 'Evaluation JSON schema mismatch.'
}

$probeText = & $exe cpu-probe --iterations 1000 --json
if ($LASTEXITCODE -ne 0) { throw 'CPU probe failed.' }
$probe = $probeText | ConvertFrom-Json
if ($probe.kind -ne 'cpu_integer_probe' -or $probe.inference_benchmark -ne $false) {
    throw 'CPU probe JSON schema mismatch.'
}

# Exercise the public-facing PowerShell demonstration on the exact release binary.
# It prints a bounded receipt without exposing host or adapter identifiers.
$demoOutput = @(& (Join-Path $PSScriptRoot 'demo.ps1') -ExecutablePath $exe)
if ($demoOutput.Count -ne 1) {
    throw 'The PowerShell demonstration did not return one receipt.'
}
$demoReceipt = ConvertFrom-Json -InputObject ([string]$demoOutput[0])
if ($demoReceipt.kind -ne 'nodecaliper_demo_receipt' -or
    $demoReceipt.status -ne 'passed' -or
    $demoReceipt.real_inference_measured -ne $false -or
    $demoReceipt.identifying_hardware_details_included -ne $false) {
    throw 'The PowerShell demonstration receipt is inconsistent.'
}
Write-Output 'Privacy-safe PowerShell reviewer demonstration passed.'

# Prove the browser GUI API on the exact native release executable without opening a window.
$oldGuiBinary = $env:NODECALIPER_GUI_BINARY
try {
    $env:NODECALIPER_GUI_BINARY = $exe
    & $pythonCommand.Source @pythonPrefix -B (Join-Path $repoRoot 'tests\test_gui.py')
    if ($LASTEXITCODE -ne 0) { throw 'NodeCaliper GUI regression and live CLI checks failed.' }
} finally {
    if ($null -eq $oldGuiBinary) { Remove-Item Env:NODECALIPER_GUI_BINARY -ErrorAction SilentlyContinue }
    else { $env:NODECALIPER_GUI_BINARY = $oldGuiBinary }
}
Write-Output 'Local browser GUI tests and real CLI smoke passed.'

# Validate the actual release executable using a test-owned GGUF structure fixture.
# Never create files outside Cargo's existing target directory.
$fixturePath = Join-Path $targetDirectory (
    'nodecaliper-smoke-' + [guid]::NewGuid().ToString('N') + '.gguf'
)
$fixtureCreated = $false
try {
    $stream = [System.IO.File]::Open(
        $fixturePath,
        [System.IO.FileMode]::CreateNew,
        [System.IO.FileAccess]::Write,
        [System.IO.FileShare]::None
    )
    $fixtureCreated = $true
    try {
        $writer = New-Object System.IO.BinaryWriter($stream)
        try {
            if (-not [System.BitConverter]::IsLittleEndian) {
                throw 'This GGUF synthetic fixture requires a little-endian host.'
            }

            $writer.Write([System.Text.Encoding]::ASCII.GetBytes('GGUF'))
            $writer.Write([uint32]3)
            $writer.Write([uint64]1)
            $writer.Write([uint64]2)

            $entries = @(
                [pscustomobject]@{ Key = 'general.name'; Value = 'not-for-public-report' }
                [pscustomobject]@{ Key = 'general.architecture'; Value = 'llama' }
            )
            foreach ($entry in $entries) {
                $key = [System.Text.Encoding]::ASCII.GetBytes($entry.Key)
                $val = [System.Text.Encoding]::ASCII.GetBytes($entry.Value)
                $writer.Write([uint64]$key.Length)
                $writer.Write($key)
                $writer.Write([uint32]8)
                $writer.Write([uint64]$val.Length)
                $writer.Write($val)
            }

            $tensorName = [System.Text.Encoding]::ASCII.GetBytes('private.tensor.name')
            $writer.Write([uint64]$tensorName.Length)
            $writer.Write($tensorName)
            $writer.Write([uint32]1) # one dimension
            $writer.Write([uint64]32) # Q4_0 block row
            $writer.Write([uint32]2) # GGML_TYPE_Q4_0
            $writer.Write([uint64]0) # tensor data offset
            while (($stream.Position % 32) -ne 0) {
                $writer.Write([byte]0)
            }
            $writer.Write([byte[]](1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18))
        }
        finally {
            $writer.Dispose()
        }
    }
    finally {
        $stream.Dispose()
    }

    $summaryText = & $exe model-summary --file $fixturePath --json
    if ($LASTEXITCODE -ne 0) { throw 'Model summary smoke execution failed.' }
    $summary = $summaryText | ConvertFrom-Json
    if ($summary.schema_version -ne 1 -or
        $summary.kind -ne 'model_metadata_summary' -or
        $summary.architecture -ne 'llama' -or
        $summary.metadata_entries_declared -ne 2 -or
        $summary.metadata_entries_scanned -ne 2 -or
        $summary.metadata_scan_complete -ne $true -or
        $summary.contents_validated -ne $false -or
        $summaryText -match 'not-for-public-report') {
        throw 'Model summary JSON schema, scope or redaction mismatch.'
    }
    Write-Output 'Positive test passed: GGUF metadata summary and private-text redaction'

    $validationText = & $exe model-validate --file $fixturePath --json
    if ($LASTEXITCODE -ne 0) { throw 'Model structure validation smoke execution failed.' }
    $validation = $validationText | ConvertFrom-Json
    if ($validation.schema_version -ne 1 -or
        $validation.kind -ne 'gguf_structure_validation' -or
        $validation.metadata_entries_scanned -ne 2 -or
        $validation.tensor_count_declared -ne 1 -or
        $validation.tensor_entries_scanned -ne 1 -or
        $validation.structure_validated -ne $true -or
        $validation.tensor_payloads_read -ne $false -or
        $validation.contents_validated -ne $false -or
        $validation.runtime_compatibility_verified -ne $false -or
        $validationText -match 'not-for-public-report|private\.tensor\.name' -or
        $validationText -match [regex]::Escape($fixturePath)) {
        throw 'Model structure validation JSON schema, scope or redaction mismatch.'
    }
    Write-Output 'Positive test passed: GGUF tensor structure and payload-read boundary'
}
finally {
    if ($fixtureCreated) {
        Remove-Item -LiteralPath $fixturePath -Force -ErrorAction Stop
    }
}

# PowerShell 5.1 may report expected native stderr as a terminating error.
# Use the child's exit code and diagnostic directly for negative controls.
function Assert-NativeRejection {
    param(
        [Parameter(Mandatory = $true)][string]$Arguments,
        [Parameter(Mandatory = $true)][string]$ExpectedError,
        [Parameter(Mandatory = $true)][string]$Case
    )

    $start = New-Object System.Diagnostics.ProcessStartInfo
    $start.FileName = (Resolve-Path -LiteralPath $exe).Path
    # Windows PowerShell's location can differ from the process working directory.
    # Resolve relative test inputs against the checked-out repository explicitly.
    $start.WorkingDirectory = $repoRoot
    $start.Arguments = $Arguments
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.RedirectStandardError = $true

    $child = New-Object System.Diagnostics.Process
    $child.StartInfo = $start
    $started = $false
    try {
        $started = $child.Start()
        if (-not $started) {
            throw 'Expected-rejection executable could not start.'
        }

        $errorRead = $child.StandardError.ReadToEndAsync()
        if (-not $child.WaitForExit(10000)) {
            throw 'Expected-rejection executable exceeded the 10-second limit.'
        }

        $errorText = $errorRead.GetAwaiter().GetResult()
        $matched = $errorText.Contains($ExpectedError)
        if ($child.ExitCode -ne 2 -or -not $matched) {
            throw "Negative test [$Case] failed (exit=$($child.ExitCode), expected_exit=2, diagnostic_match=$matched)."
        }
        Write-Output "Negative test passed: $Case"
    }
    finally {
        if ($started -and -not $child.HasExited) {
            $child.Kill()
            if (-not $child.WaitForExit(3000)) {
                throw 'Owned negative-test process did not terminate after cancellation.'
            }
        }
        $child.Dispose()
    }
}

Assert-NativeRejection -Arguments 'model-header --file Cargo.toml --json' `
    -ExpectedError 'unsupported model header' -Case 'invalid GGUF header'
Assert-NativeRejection -Arguments 'model-summary --file Cargo.toml --json' `
    -ExpectedError 'unsupported model header' -Case 'invalid model metadata source'
Assert-NativeRejection -Arguments 'model-validate --file Cargo.toml --json' `
    -ExpectedError 'unsupported model header' -Case 'invalid model structure source'
Assert-NativeRejection -Arguments 'cpu-probe --iterations 5000001' `
    -ExpectedError 'iterations must be between 1 and 5000000' -Case 'excessive CPU iterations'

& (Join-Path $PSScriptRoot 'check-package.ps1') -Revision $revision -TargetDirectory $checkTargetDirectory

$binaryPackageScript = Join-Path $PSScriptRoot 'package-binary.py'
& $pythonCommand.Source @pythonPrefix $binaryPackageScript
if ($LASTEXITCODE -ne 0) { throw 'Native binary package validation failed.' }

Write-Output 'NodeCaliper local checks passed for this checkout.'

}
finally {
    Pop-Location
    if ($null -eq $previousJobs) {
        Remove-Item Env:CARGO_BUILD_JOBS -ErrorAction SilentlyContinue
    } else {
        $env:CARGO_BUILD_JOBS = $previousJobs
    }
    if ($null -eq $previousTargetDirectory) {
        Remove-Item Env:CARGO_TARGET_DIR -ErrorAction SilentlyContinue
    } else {
        $env:CARGO_TARGET_DIR = $previousTargetDirectory
    }
    if ($null -eq $previousEncodedRustFlags) {
        Remove-Item Env:CARGO_ENCODED_RUSTFLAGS -ErrorAction SilentlyContinue
    } else {
        $env:CARGO_ENCODED_RUSTFLAGS = $previousEncodedRustFlags
    }
}
