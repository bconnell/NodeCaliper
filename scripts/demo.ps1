# SPDX-License-Identifier: MPL-2.0
# Read-only, privacy-safe demonstration for an already built NodeCaliper executable.
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [ValidateNotNullOrEmpty()]
    [string]$ExecutablePath
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

if (-not (Test-Path -LiteralPath $ExecutablePath -PathType Leaf)) {
    throw 'NodeCaliper demo executable was not found.'
}
$executable = (Resolve-Path -LiteralPath $ExecutablePath -ErrorAction Stop).Path

function Invoke-DemoJson {
    param(
        [Parameter(Mandatory = $true)][string]$Case,
        [Parameter(Mandatory = $true)][string[]]$CommandArguments
    )

    # NodeCaliper currently emits exactly one JSON document per successful CLI call.
    $lines = @(& $executable @CommandArguments)
    if ($LASTEXITCODE -ne 0 -or $lines.Count -ne 1) {
        throw "NodeCaliper $Case demonstration failed."
    }
    try {
        $value = ConvertFrom-Json -InputObject ([string]$lines[0]) -ErrorAction Stop
    } catch {
        throw "NodeCaliper $Case returned invalid JSON."
    }
    if ($null -eq $value -or $value.schema_version -ne 1) {
        throw "NodeCaliper $Case returned an unsupported schema."
    }
    return $value
}

$inspection = Invoke-DemoJson -Case 'hardware inspection' -CommandArguments @('inspect', '--json')
if ($inspection.kind -ne 'hardware_snapshot' -or
    $null -eq $inspection.gpu_inventory -or
    @('complete', 'partial', 'unavailable') -notcontains $inspection.gpu_inventory.status -or
    $inspection.claims.model_gpu_fit_verified -ne $false -or
    $inspection.claims.runtime_gpu_allocation_measured -ne $false) {
    throw 'NodeCaliper hardware demonstration claims are inconsistent.'
}

$estimate = Invoke-DemoJson -Case 'memory estimate' -CommandArguments @(
    'evaluate', '--model-bytes', '4294967296', '--json'
)
if ($estimate.kind -ne 'memory_budget_estimate' -or
    $estimate.model_bytes -ne 4294967296 -or
    $estimate.inference_verified -ne $false -or
    [string]::IsNullOrWhiteSpace([string]$estimate.status)) {
    throw 'NodeCaliper memory demonstration claims are inconsistent.'
}

$probe = Invoke-DemoJson -Case 'CPU probe' -CommandArguments @(
    'cpu-probe', '--iterations', '10000', '--json'
)
if ($probe.kind -ne 'cpu_integer_probe' -or
    $probe.iterations -ne 10000 -or
    $probe.inference_benchmark -ne $false) {
    throw 'NodeCaliper CPU demonstration claims are inconsistent.'
}

# Do not print host identifiers, GPU names, OS memory totals or raw inspection JSON.
# This receipt is a smoke-test result, not a model inference benchmark.
[pscustomobject][ordered]@{
    schema_version = 1
    kind = 'nodecaliper_demo_receipt'
    status = 'passed'
    hardware_inspection_executed = $true
    model_bytes_supplied = [long]4294967296
    estimate_status = [string]$estimate.status
    cpu_probe_iterations = 10000
    real_inference_measured = $false
    identifying_hardware_details_included = $false
} | ConvertTo-Json -Compress
