# SPDX-License-Identifier: MPL-2.0
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [ValidatePattern('^[0-9a-f]{40}$')]
    [string]$Revision,

    [Parameter(Mandatory = $true)]
    [string]$TargetDirectory
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$repoRoot = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$targetBase = (Resolve-Path -LiteralPath (Join-Path $repoRoot 'target')).Path
$resolvedTarget = (Resolve-Path -LiteralPath $TargetDirectory).Path
$targetPrefix = $targetBase.TrimEnd('\') + '\'
$previousTargetDirectory = $env:CARGO_TARGET_DIR
$packageWorkDirectory = $null

function Assert-ResourceHeadroom {
    param([Parameter(Mandatory = $true)][string]$Path)

    $driveRoot = [System.IO.Path]::GetPathRoot($Path)
    $driveName = $driveRoot.TrimEnd('\').TrimEnd(':')
    $drive = Get-PSDrive -Name $driveName -ErrorAction Stop
    if ($null -eq $drive.Free -or $drive.Free -lt 1GB) {
        throw 'At least 1 GiB of verified free disk space is required for Windows source-package validation.'
    }

    $memory = Get-CimInstance -ClassName Win32_OperatingSystem -ErrorAction Stop
    if ($null -eq $memory.FreePhysicalMemory -or $memory.FreePhysicalMemory -lt 1048576) {
        throw 'At least 1 GiB of available physical RAM is required for Windows source-package validation.'
    }
    if ($null -eq $memory.FreeVirtualMemory -or $memory.FreeVirtualMemory -lt 1048576) {
        throw 'At least 1 GiB of available virtual memory is required for Windows source-package validation.'
    }

    $commit = Get-CimInstance -ClassName Win32_PerfFormattedData_PerfOS_Memory -ErrorAction Stop
    if ($null -eq $commit.CommitLimit -or $null -eq $commit.CommittedBytes -or
        $commit.CommitLimit -lt $commit.CommittedBytes -or
        ($commit.CommitLimit - $commit.CommittedBytes) -lt 1GB) {
        throw 'At least 1 GiB of verified memory commit headroom is required for Windows source-package validation.'
    }
}

function Get-TrackedPackageFiles {
    $entries = @(& git ls-files --stage)
    if ($LASTEXITCODE -ne 0 -or $entries.Count -eq 0) {
        throw 'Cannot inspect the Git index for package validation.'
    }

    $tracked = New-Object 'System.Collections.Generic.List[string]'
    $trackedBytes = [long]0
    foreach ($entry in $entries) {
        $match = [regex]::Match([string]$entry, '^(?<mode>[0-9]{6}) \S+ [0-3]\t(?<path>.*)$')
        if (-not $match.Success -or $match.Groups['mode'].Value -notin @('100644', '100755')) {
            throw 'Package validation refuses an unparseable index entry, symlink, or submodule.'
        }

        $relative = $match.Groups['path'].Value
        $segments = $relative.Replace('\', '/').Split('/')
        if ([string]::IsNullOrWhiteSpace($relative) -or
            $relative -match '^[\\/]' -or
            $relative -match '^[A-Za-z]:' -or
            @($segments | Where-Object { $_ -eq '' -or $_ -eq '.' -or $_ -eq '..' }).Count -gt 0) {
            throw 'Package validation found an unsafe Git index path.'
        }
        $sourcePath = Join-Path $repoRoot $relative.Replace('/', '\')
        if (-not (Test-Path -LiteralPath $sourcePath -PathType Leaf)) {
            throw 'A tracked package source file is missing from the checkout.'
        }
        $source = Get-Item -LiteralPath $sourcePath -ErrorAction Stop
        if (($source.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) {
            throw 'Package validation refuses a reparse-point source file.'
        }

        $trackedBytes += $source.Length
        if ($trackedBytes -gt 64MB -or $tracked.Count -ge 512) {
            throw 'Tracked source exceeds the 64 MiB or 512-file package validation bound.'
        }
        $tracked.Add($relative.Replace('\', '/'))
    }

    return ,$tracked
}

function Get-CargoPackageFiles {
    param(
        [Parameter(Mandatory = $true)][string]$ManifestPath,
        [Parameter(Mandatory = $true)][string]$PackageRootName
    )

    $listed = @(& cargo package --list --locked --offline --manifest-path $ManifestPath)
    if ($LASTEXITCODE -ne 0 -or $listed.Count -eq 0 -or $listed.Count -gt 512) {
        throw 'Cargo could not produce a bounded source-package file list.'
    }

    $files = @{}
    $unpackedBytes = [long]0
    foreach ($line in $listed) {
        $relative = ([string]$line).Trim().Replace('\', '/')
        if ($relative.StartsWith('./', [StringComparison]::Ordinal)) {
            $relative = $relative.Substring(2)
        }
        if ($relative.StartsWith(($PackageRootName + '/'), [StringComparison]::Ordinal)) {
            $relative = $relative.Substring($PackageRootName.Length + 1)
        }
        $segments = $relative.Split('/')
        if ([string]::IsNullOrWhiteSpace($relative) -or
            $relative -match '^[A-Za-z]:' -or
            $relative -match '[\x00-\x1F\x7F]' -or
            @($segments | Where-Object { $_ -eq '' -or $_ -eq '.' -or $_ -eq '..' }).Count -gt 0) {
            throw 'Cargo listed an unsafe source-package path.'
        }
        if ($files.ContainsKey($relative)) {
            throw 'Cargo listed a duplicate source-package path.'
        }
        $files.Add($relative, $true)

        if ($relative -ne 'Cargo.toml' -and $relative -ne '.cargo_vcs_info.json') {
            $sourceRelative = if ($relative -eq 'Cargo.toml.orig') { 'Cargo.toml' } else { $relative }
            $sourcePath = Join-Path $repoRoot $sourceRelative.Replace('/', '\')
            if (-not (Test-Path -LiteralPath $sourcePath -PathType Leaf)) {
                throw 'Cargo listed a package file that cannot be bounded against the checkout.'
            }
            $unpackedBytes += (Get-Item -LiteralPath $sourcePath -ErrorAction Stop).Length
            if ($unpackedBytes -gt 64MB) {
                throw 'Source-package contents exceed the 64 MiB extraction bound.'
            }
        }
    }

    foreach ($required in @('Cargo.toml', 'Cargo.lock', 'README.md', 'LICENSE', 'THIRD-PARTY-NOTICES.md', '.cargo_vcs_info.json')) {
        if (-not $files.ContainsKey($required)) {
            throw "Source package is missing required file: $required"
        }
    }

    $licenseFiles = @(& git ls-files -- third-party-licenses)
    if ($LASTEXITCODE -ne 0 -or $licenseFiles.Count -eq 0) {
        throw 'Cannot identify tracked third-party license files.'
    }
    foreach ($licenseFile in $licenseFiles) {
        if (-not $files.ContainsKey(([string]$licenseFile).Replace('\', '/'))) {
            throw 'Source package omits a tracked third-party license file.'
        }
    }

    return [pscustomobject]@{
        Files        = $files
        LicenseCount = $licenseFiles.Count
    }
}

function Assert-InstalledNegativeControl {
    param(
        [Parameter(Mandatory = $true)][string]$Executable,
        [Parameter(Mandatory = $true)][string]$InvalidPath
    )

    $start = New-Object System.Diagnostics.ProcessStartInfo
    $start.FileName = $Executable
    $start.WorkingDirectory = $repoRoot
    $start.Arguments = 'model-validate --file "' + $InvalidPath + '" --json'
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.RedirectStandardInput = $true
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true

    $child = New-Object System.Diagnostics.Process
    $child.StartInfo = $start
    $started = $false
    try {
        $started = $child.Start()
        if (-not $started) {
            throw 'Installed negative-control executable could not start.'
        }
        $child.StandardInput.Close()
        $stdoutRead = $child.StandardOutput.ReadToEndAsync()
        $stderrRead = $child.StandardError.ReadToEndAsync()
        if (-not $child.WaitForExit(10000)) {
            throw 'Installed negative-control executable exceeded the 10-second limit.'
        }
        $stdout = $stdoutRead.GetAwaiter().GetResult()
        $stderr = $stderrRead.GetAwaiter().GetResult()
        if ($child.ExitCode -ne 2 -or
            -not $stderr.Contains('unsupported model header') -or
            $stdout.Contains($InvalidPath) -or $stderr.Contains($InvalidPath)) {
            throw 'Installed executable did not reject the package manifest without disclosing its path.'
        }
        Write-Output 'Installed negative control passed: non-GGUF package manifest rejected and path redacted'
    }
    finally {
        if ($started -and -not $child.HasExited) {
            $child.Kill()
            if (-not $child.WaitForExit(3000)) {
                throw 'Owned installed negative-control process did not terminate after cancellation.'
            }
        }
        $child.Dispose()
    }
}

if (-not $resolvedTarget.StartsWith($targetPrefix, [StringComparison]::OrdinalIgnoreCase)) {
    throw 'Package validation target must remain beneath the repository target directory.'
}
$targetInfo = Get-Item -LiteralPath $resolvedTarget -ErrorAction Stop
$targetBaseInfo = Get-Item -LiteralPath $targetBase -ErrorAction Stop
if (-not $targetInfo.PSIsContainer -or
    ($targetInfo.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0 -or
    ($targetBaseInfo.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) {
    throw 'Package validation requires non-reparse target directories.'
}

Push-Location -LiteralPath $repoRoot
try {
    $dirty = @(& git status --porcelain=v1 --untracked-files=all)
    if ($LASTEXITCODE -ne 0 -or $dirty.Count -ne 0) {
        throw 'Source-package validation requires a clean Git checkout.'
    }
    $actualRevision = (& git rev-parse --verify HEAD).Trim()
    if ($LASTEXITCODE -ne 0 -or $actualRevision -ne $Revision) {
        throw 'Source-package validation revision does not match the checked candidate.'
    }

    Assert-ResourceHeadroom -Path $resolvedTarget
    $null = Get-TrackedPackageFiles
    $manifestPath = Join-Path $repoRoot 'Cargo.toml'
    $metadataText = (& cargo metadata --no-deps --format-version 1 --locked --offline --manifest-path $manifestPath) -join [Environment]::NewLine
    if ($LASTEXITCODE -ne 0) {
        throw 'Cargo package metadata could not be read.'
    }
    $metadata = ConvertFrom-Json -InputObject $metadataText
    $packages = @($metadata.packages | Where-Object { $_.name -eq 'nodecaliper' })
    if ($packages.Count -ne 1) {
        throw 'Cargo metadata did not identify exactly one NodeCaliper package.'
    }
    $packageName = [string]$packages[0].name
    $packageVersion = [string]$packages[0].version
    if ($packageName -notmatch '^[A-Za-z0-9_-]+$' -or
        $packageVersion -notmatch '^[A-Za-z0-9.+-]+$') {
        throw 'Cargo returned an unsafe package identity.'
    }
    $packageRootName = $packageName + '-' + $packageVersion
    $packageContents = Get-CargoPackageFiles -ManifestPath $manifestPath -PackageRootName $packageRootName
    $expectedFiles = $packageContents.Files

    $packageWorkDirectory = Join-Path $targetBase ('nodecaliper-package-' + [guid]::NewGuid().ToString('N'))
    if (Test-Path -LiteralPath $packageWorkDirectory) {
        throw 'Unique package work directory unexpectedly already exists.'
    }
    $null = New-Item -ItemType Directory -Path $packageWorkDirectory -ErrorAction Stop
    $packageTarget = Join-Path $packageWorkDirectory 'cargo-target'
    $unpackRoot = Join-Path $packageWorkDirectory 'unpacked'
    $installRoot = Join-Path $packageWorkDirectory 'install'
    $null = New-Item -ItemType Directory -Path $unpackRoot -ErrorAction Stop

    $env:CARGO_TARGET_DIR = $packageTarget
    & cargo package --locked --no-verify --offline --jobs 1 --manifest-path $manifestPath
    if ($LASTEXITCODE -ne 0) {
        throw 'Cargo source-package creation failed.'
    }

    $archivePath = Join-Path $packageTarget ('package\' + $packageRootName + '.crate')
    if (-not (Test-Path -LiteralPath $archivePath -PathType Leaf)) {
        throw 'Cargo did not create the expected source-package archive.'
    }
    $archiveInfo = Get-Item -LiteralPath $archivePath -ErrorAction Stop
    if ($archiveInfo.Length -le 0 -or $archiveInfo.Length -gt 64MB) {
        throw 'Source-package archive is empty or exceeds the 64 MiB bound.'
    }

    $tar = Get-Command tar.exe -ErrorAction Stop
    $archiveEntries = @(& $tar.Source -tzf $archivePath)
    if ($LASTEXITCODE -ne 0 -or $archiveEntries.Count -eq 0 -or $archiveEntries.Count -gt 512) {
        throw 'Source-package archive listing is invalid or exceeds 512 entries.'
    }
    $seenEntries = @{}
    $seenFiles = @{}
    foreach ($entry in $archiveEntries) {
        $member = ([string]$entry).Trim().Replace('\', '/')
        $isDirectory = $member.EndsWith('/')
        $member = $member.TrimEnd('/')
        $segments = $member.Split('/')
        if ([string]::IsNullOrWhiteSpace($member) -or
            $member -match '^[A-Za-z]:' -or
            $member -match '[\x00-\x1F\x7F]' -or
            $segments[0] -ne $packageRootName -or
            @($segments | Where-Object { $_ -eq '' -or $_ -eq '.' -or $_ -eq '..' }).Count -gt 0) {
            throw 'Source-package archive contains an unsafe path.'
        }
        if ($seenEntries.ContainsKey($member)) {
            throw 'Source-package archive contains a duplicate path.'
        }
        $seenEntries.Add($member, $true)

        if ($segments.Count -eq 1) {
            if (-not $isDirectory) {
                throw 'Source-package archive contains a file outside its package directory.'
            }
            continue
        }
        $relative = ($segments | Select-Object -Skip 1) -join '/'
        if ($isDirectory) {
            $prefix = $relative + '/'
            $hasPackagedChild = $false
            foreach ($expected in $expectedFiles.Keys) {
                if ($expected.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase)) {
                    $hasPackagedChild = $true
                    break
                }
            }
            if (-not $hasPackagedChild) {
                throw 'Source-package archive contains an unexpected empty directory.'
            }
        } else {
            if (-not $expectedFiles.ContainsKey($relative) -or $seenFiles.ContainsKey($relative)) {
                throw 'Source-package archive contains an unexpected or duplicate file.'
            }
            $seenFiles.Add($relative, $true)
        }
    }
    if ($seenFiles.Count -ne $expectedFiles.Count) {
        throw 'Source-package archive file list does not match Cargo package contents.'
    }

    & $tar.Source -xzf $archivePath -C $unpackRoot
    if ($LASTEXITCODE -ne 0) {
        throw 'Source-package archive extraction failed.'
    }
    $packageRoot = Join-Path $unpackRoot $packageRootName
    if (-not (Test-Path -LiteralPath $packageRoot -PathType Container)) {
        throw 'Extracted source-package root is missing.'
    }
    $extracted = @(Get-ChildItem -LiteralPath $packageRoot -Recurse -Force)
    if ($extracted.Count -gt 512) {
        throw 'Extracted source-package entry count exceeds the 512-entry bound.'
    }
    $extractedBytes = [long]0
    foreach ($item in $extracted) {
        if (($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) {
            throw 'Extracted source package contains a reparse point.'
        }
        if (-not $item.PSIsContainer) {
            $extractedBytes += $item.Length
            if ($extractedBytes -gt 64MB) {
                throw 'Extracted source package exceeds the 64 MiB bound.'
            }
        }
    }

    $provenancePath = Join-Path $packageRoot '.cargo_vcs_info.json'
    $provenance = ConvertFrom-Json -InputObject (Get-Content -LiteralPath $provenancePath -Raw)
    if ($provenance.git.sha1 -ne $Revision) {
        throw 'Source-package revision marker does not match the tested checkout.'
    }
    $dirtyProperty = $provenance.git.PSObject.Properties['dirty']
    if ($null -ne $dirtyProperty -and $dirtyProperty.Value -ne $false) {
        throw 'Source-package provenance reports a dirty checkout.'
    }

    foreach ($relative in $expectedFiles.Keys) {
        $packagedPath = Join-Path $packageRoot $relative.Replace('/', '\')
        if (-not (Test-Path -LiteralPath $packagedPath -PathType Leaf)) {
            throw 'An expected Cargo package file is absent after extraction.'
        }
        if ($relative -eq 'Cargo.toml' -or $relative -eq '.cargo_vcs_info.json') {
            continue
        }
        $sourceRelative = if ($relative -eq 'Cargo.toml.orig') { 'Cargo.toml' } else { $relative }
        $sourceBlob = (& git rev-parse --verify ('HEAD:' + $sourceRelative)).Trim()
        if ($LASTEXITCODE -ne 0 -or $sourceBlob -notmatch '^[0-9a-f]{40}$') {
            throw 'A packaged source file cannot be matched to a committed Git blob.'
        }
        $packageBlob = (& git hash-object ('--path=' + $sourceRelative) -- $packagedPath).Trim()
        if ($LASTEXITCODE -ne 0 -or $packageBlob -notmatch '^[0-9a-f]{40}$') {
            throw 'A packaged source file could not be hashed with Git clean filters.'
        }
        if ($sourceBlob -ne $packageBlob) {
            throw ("Packaged source file '{0}' differs from its committed Git content." -f $relative)
        }
    }

    Write-Output ("Source archive inspected: {0}; {1} files; {2} third-party license files; {3} bytes; SHA-256 {4}; revision {5}." -f $archiveInfo.Name, $expectedFiles.Count, $packageContents.LicenseCount, $archiveInfo.Length, (Get-FileHash -LiteralPath $archivePath -Algorithm SHA256).Hash, $Revision)

    $env:CARGO_TARGET_DIR = $resolvedTarget
    Assert-ResourceHeadroom -Path $resolvedTarget
    & cargo test --all-targets --locked --offline --jobs 1 --manifest-path (Join-Path $packageRoot 'Cargo.toml') -- --test-threads=1
    if ($LASTEXITCODE -ne 0) {
        throw 'Extracted Windows source-package tests failed.'
    }

    Assert-ResourceHeadroom -Path $resolvedTarget
    & cargo install --locked --offline --jobs 1 --path $packageRoot --root $installRoot --target-dir $resolvedTarget
    if ($LASTEXITCODE -ne 0) {
        throw 'Offline installation from the extracted Windows source package failed.'
    }
    $installedBinary = Join-Path $installRoot ('bin\' + $packageName + '.exe')
    if (-not (Test-Path -LiteralPath $installedBinary -PathType Leaf)) {
        throw 'Cargo did not install the expected Windows executable.'
    }

    $versionOutput = (& $installedBinary --version) -join [Environment]::NewLine
    if ($LASTEXITCODE -ne 0 -or $versionOutput.Trim() -ne ($packageName + ' ' + $packageVersion)) {
        throw 'Installed Windows executable reported an unexpected version.'
    }
    $inspectOutput = (& $installedBinary inspect --json) -join [Environment]::NewLine
    if ($LASTEXITCODE -ne 0) {
        throw 'Installed Windows executable hardware inspection failed.'
    }
    $inspect = ConvertFrom-Json -InputObject $inspectOutput
    if ($inspect.schema_version -ne 1 -or $inspect.kind -ne 'hardware_snapshot' -or
        $inspectOutput.Contains($repoRoot) -or $inspectOutput.Contains($packageWorkDirectory)) {
        throw 'Installed Windows hardware JSON schema or path-redaction check failed.'
    }
    $evaluationOutput = (& $installedBinary evaluate --model-bytes 1048576 --json) -join [Environment]::NewLine
    if ($LASTEXITCODE -ne 0) {
        throw 'Installed Windows executable memory evaluation failed.'
    }
    $evaluation = ConvertFrom-Json -InputObject $evaluationOutput
    if ($evaluation.schema_version -ne 1 -or
        $evaluation.kind -ne 'memory_budget_estimate' -or
        $evaluation.inference_verified -ne $false -or
        $evaluationOutput.Contains($repoRoot) -or
        $evaluationOutput.Contains($packageWorkDirectory)) {
        throw 'Installed Windows evaluation schema, claim, or path-redaction check failed.'
    }
    Assert-InstalledNegativeControl -Executable $installedBinary -InvalidPath (Join-Path $packageRoot 'Cargo.toml')
    Write-Output 'Windows extracted source-package tests, offline install, and installed-executable smokes passed.'
}
finally {
    Pop-Location
    if ($null -eq $previousTargetDirectory) {
        Remove-Item Env:CARGO_TARGET_DIR -ErrorAction SilentlyContinue
    } else {
        $env:CARGO_TARGET_DIR = $previousTargetDirectory
    }
    if ($null -ne $packageWorkDirectory -and (Test-Path -LiteralPath $packageWorkDirectory)) {
        $resolvedWork = [System.IO.Path]::GetFullPath($packageWorkDirectory)
        $workItem = Get-Item -LiteralPath $packageWorkDirectory -ErrorAction Stop
        if ($resolvedWork.StartsWith($targetPrefix, [StringComparison]::OrdinalIgnoreCase) -and
            $workItem.PSIsContainer -and
            ($workItem.Attributes -band [IO.FileAttributes]::ReparsePoint) -eq 0 -and
            $workItem.Name -match '^nodecaliper-package-[0-9a-f]{32}$') {
            Remove-Item -LiteralPath $packageWorkDirectory -Recurse -Force -ErrorAction Stop
        } else {
            Write-Warning 'Package cleanup skipped because the owned temporary directory failed its safety check.'
        }
    }
}
