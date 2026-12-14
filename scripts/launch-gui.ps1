# SPDX-License-Identifier: MPL-2.0
# Starts the real local GUI, reusing an existing executable before considering a build.
[CmdletBinding()]
param(
    [string]$ExecutablePath,
    [switch]$NoBrowser
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$binary = $null

if (-not [string]::IsNullOrWhiteSpace($ExecutablePath)) {
    $binary = (Resolve-Path -LiteralPath $ExecutablePath -ErrorAction Stop).Path
} else {
    foreach ($candidate in @(
        (Join-Path $root 'nodecaliper.exe'),
        (Join-Path $root 'target\check\release\nodecaliper.exe'),
        (Join-Path $root 'target\release\nodecaliper.exe')
    )) {
        if (Test-Path -LiteralPath $candidate -PathType Leaf) {
            $binary = $candidate
            break
        }
    }
}
if ($null -eq $binary) {
    # Avoid a cold build on a memory-constrained machine without safe headroom.
    $os = Get-CimInstance -ClassName Win32_OperatingSystem -ErrorAction Stop
    $commit = Get-CimInstance -ClassName Win32_PerfFormattedData_PerfOS_Memory -ErrorAction Stop
    $drive = Get-PSDrive -Name (Get-Item -LiteralPath $root).PSDrive.Name -ErrorAction Stop
    if ($null -eq $os.FreePhysicalMemory -or $os.FreePhysicalMemory -lt 1048576 -or
        $null -eq $os.FreeVirtualMemory -or $os.FreeVirtualMemory -lt 1048576 -or
        $null -eq $commit.CommitLimit -or $null -eq $commit.CommittedBytes -or
        ($commit.CommitLimit - $commit.CommittedBytes) -lt 1GB -or
        $null -eq $drive.Free -or $drive.Free -lt 1GB) {
        throw 'No existing binary. Serial compilation requires at least 1 GiB verified physical RAM, virtual memory, commit and disk headroom.'
    }
    if ($env:PROCESSOR_ARCHITECTURE -ne 'AMD64') {
        throw 'Automatic compilation is supported only from a Windows x64 process.'
    }
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        throw 'Cargo is required to build NodeCaliper when no executable exists.'
    }
    $target = Join-Path $root 'target'
    $check = Join-Path $target 'check'
    foreach ($path in @($target, $check)) {
        if (Test-Path -LiteralPath $path) {
            $item = Get-Item -LiteralPath $path -ErrorAction Stop
            if (-not $item.PSIsContainer -or
                ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) {
                throw 'Build target must be a normal, non-reparse directory.'
            }
        }
    }
    $oldTarget = $env:CARGO_TARGET_DIR
    $oldJobs = $env:CARGO_BUILD_JOBS
    try {
        $env:CARGO_TARGET_DIR = $check
        $env:CARGO_BUILD_JOBS = '1'
        Push-Location -LiteralPath $root
        try {
            & cargo build --release --locked --jobs 1
            if ($LASTEXITCODE -ne 0) { throw 'NodeCaliper release build failed.' }
        } finally { Pop-Location }
    } finally {
        if ($null -eq $oldTarget) { Remove-Item Env:CARGO_TARGET_DIR -ErrorAction SilentlyContinue }
        else { $env:CARGO_TARGET_DIR = $oldTarget }
        if ($null -eq $oldJobs) { Remove-Item Env:CARGO_BUILD_JOBS -ErrorAction SilentlyContinue }
        else { $env:CARGO_BUILD_JOBS = $oldJobs }
    }
    $binary = Join-Path $check 'release\nodecaliper.exe'
}
if (-not (Test-Path -LiteralPath $binary -PathType Leaf)) {
    throw 'NodeCaliper executable is unavailable.'
}

$python = Get-Command python.exe -ErrorAction SilentlyContinue
$prefix = @()
if ($null -eq $python) {
    $python = Get-Command py.exe -ErrorAction SilentlyContinue
    $prefix = @('-3')
}
if ($null -eq $python) { throw 'Python 3.8 or newer is required to launch the local GUI.' }
$version = @(& $python.Source @prefix -c 'import sys; print(int(sys.version_info >= (3, 8)))')
if ($LASTEXITCODE -ne 0 -or $version.Count -ne 1 -or $version[0] -ne '1') {
    throw 'Python 3.8 or newer is required to launch the local GUI.'
}
$argsList = @('-B', (Join-Path $root 'scripts\gui.py'), '--executable', $binary)
if ($NoBrowser.IsPresent) { $argsList += '--no-browser' }
& $python.Source @prefix @argsList
if ($LASTEXITCODE -ne 0) { throw 'NodeCaliper GUI exited with an error.' }
