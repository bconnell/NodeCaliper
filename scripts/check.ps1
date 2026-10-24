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

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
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

& $exe model-header --file Cargo.toml --json *> $null
if ($LASTEXITCODE -eq 0) {
    throw 'Unsupported model header was accepted.'
}

& $exe cpu-probe --iterations 5000001 *> $null
if ($LASTEXITCODE -eq 0) {
    throw 'Unbounded CPU probe was not rejected.'
}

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
