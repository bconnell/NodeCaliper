# SPDX-License-Identifier: MPL-2.0
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$repoRoot = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$previousJobs = $env:CARGO_BUILD_JOBS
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
    if ($null -eq $memory.FreeVirtualMemory -or $memory.FreeVirtualMemory -lt 1048576) {
        throw 'At least 1 GiB of available virtual memory is required.'
    }
    $env:CARGO_BUILD_JOBS = '1'

    if (-not (Get-Command git -ErrorAction SilentlyContinue)) {
        throw 'Git is required to identify the exact tested revision.'
    }
    $dirty = @(& git status --porcelain=v1 --untracked-files=all)
    if ($LASTEXITCODE -ne 0 -or $dirty.Count -ne 0) {
        throw 'Validation requires a clean Git checkout for reproducible proof.'
    }
    $revision = (& git rev-parse --verify HEAD).Trim()
    if ($LASTEXITCODE -ne 0 -or $revision -notmatch '^[0-9a-f]{40}
    throw 'Rust and Cargo must be installed to run the local gates.'
}

& cargo fmt --all -- --check
if ($LASTEXITCODE -ne 0) { throw 'cargo fmt failed.' }

& cargo clippy --all-targets --locked -- -D warnings
if ($LASTEXITCODE -ne 0) { throw 'cargo clippy failed.' }

& cargo test --all-targets --locked -- --test-threads=1
if ($LASTEXITCODE -ne 0) { throw 'cargo test failed.' }

& cargo build --release --locked
if ($LASTEXITCODE -ne 0) { throw 'cargo build --release failed.' }

$exe = Join-Path $PSScriptRoot '..\target\release\nodecaliper.exe'
if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) {
    throw 'Release executable does not exist.'
}

$inspectText = & $exe inspect --json
if ($LASTEXITCODE -ne 0) { throw 'Hardware inspection failed.' }
$inspect = $inspectText | ConvertFrom-Json
if ($inspect.schema_version -ne 1 -or $inspect.kind -ne 'hardware_snapshot') {
    throw 'Hardware JSON schema mismatch.'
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

# Validate the actual release executable using a test-owned GGUF metadata fixture.
# Never create files outside Cargo's existing target directory.
$targetDirectory = Join-Path $repoRoot 'target'
$targetInfo = Get-Item -LiteralPath $targetDirectory -ErrorAction Stop
if (-not $targetInfo.PSIsContainer -or
    ($targetInfo.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) {
    throw 'Build target must be a non-reparse directory.'
}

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
Assert-NativeRejection -Arguments 'cpu-probe --iterations 5000001' `
    -ExpectedError 'iterations must be between 1 and 5000000' -Case 'excessive CPU iterations'

Write-Output 'NodeCaliper local checks passed for this checkout.'

}
finally {
    Pop-Location
    if ($null -eq $previousJobs) {
        Remove-Item Env:CARGO_BUILD_JOBS -ErrorAction SilentlyContinue
    } else {
        $env:CARGO_BUILD_JOBS = $previousJobs
    }
}
) {
        throw 'Cannot verify tested Git commit.'
    }
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue) -or
        -not (Get-Command rustc -ErrorAction SilentlyContinue)) {
        throw 'Rust and Cargo must be installed to run the local gates.'
    }
    Write-Output "NodeCaliper source revision: $revision"
    & rustc --version
    if ($LASTEXITCODE -ne 0) { throw 'rustc identification failed.' }
    & cargo --version
    if ($LASTEXITCODE -ne 0) { throw 'Cargo identification failed.' }

& cargo fmt --all -- --check
if ($LASTEXITCODE -ne 0) { throw 'cargo fmt failed.' }

& cargo clippy --all-targets --locked -- -D warnings
if ($LASTEXITCODE -ne 0) { throw 'cargo clippy failed.' }

& cargo test --all-targets --locked -- --test-threads=1
if ($LASTEXITCODE -ne 0) { throw 'cargo test failed.' }

& cargo build --release --locked
if ($LASTEXITCODE -ne 0) { throw 'cargo build --release failed.' }

$exe = Join-Path $PSScriptRoot '..\target\release\nodecaliper.exe'
if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) {
    throw 'Release executable does not exist.'
}

$inspectText = & $exe inspect --json
if ($LASTEXITCODE -ne 0) { throw 'Hardware inspection failed.' }
$inspect = $inspectText | ConvertFrom-Json
if ($inspect.schema_version -ne 1 -or $inspect.kind -ne 'hardware_snapshot') {
    throw 'Hardware JSON schema mismatch.'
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

# Validate the actual release executable using a test-owned GGUF metadata fixture.
# Never create files outside Cargo's existing target directory.
$targetDirectory = Join-Path $repoRoot 'target'
$targetInfo = Get-Item -LiteralPath $targetDirectory -ErrorAction Stop
if (-not $targetInfo.PSIsContainer -or
    ($targetInfo.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) {
    throw 'Build target must be a non-reparse directory.'
}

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
Assert-NativeRejection -Arguments 'cpu-probe --iterations 5000001' `
    -ExpectedError 'iterations must be between 1 and 5000000' -Case 'excessive CPU iterations'

Write-Output 'NodeCaliper local checks passed for this checkout.'

}
finally {
    Pop-Location
    if ($null -eq $previousJobs) {
        Remove-Item Env:CARGO_BUILD_JOBS -ErrorAction SilentlyContinue
    } else {
        $env:CARGO_BUILD_JOBS = $previousJobs
    }
}
