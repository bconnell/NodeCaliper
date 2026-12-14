#!/usr/bin/env sh
# SPDX-License-Identifier: MPL-2.0
# Read-only reviewer demonstration; the executable must already exist.
set -eu

if [ "$#" -ne 1 ]; then
  echo 'Usage: sh scripts/demo.sh /path/to/nodecaliper' >&2
  exit 2
fi
bin=$1
case "$bin" in
  /*|./*|../*) ;;
  *) echo 'Provide an explicit executable path, not a PATH command name.' >&2; exit 2 ;;
esac
if [ ! -f "$bin" ] || [ ! -x "$bin" ]; then
  echo 'NodeCaliper demo executable was not found or is not executable.' >&2
  exit 2
fi
if ! command -v python3 >/dev/null 2>&1; then
  echo 'Python 3 is required to verify the demo receipt.' >&2
  exit 2
fi

inspection=$("$bin" inspect --json)
estimate=$("$bin" evaluate --model-bytes 4294967296 --json)
probe=$("$bin" cpu-probe --iterations 10000 --json)

# The three raw JSON values remain in this process only. Never echo them.
printf '%s\n%s\n%s\n' "$inspection" "$estimate" "$probe" | python3 -c '
import json
import sys

try:
    lines = sys.stdin.read().splitlines()
    if len(lines) != 3:
        raise ValueError()
    inspection, estimate, probe = [json.loads(line) for line in lines]
    for record in (inspection, estimate, probe):
        if not isinstance(record, dict) or record.get("schema_version") != 1:
            raise ValueError()
    gpu = inspection.get("gpu_inventory")
    claims = inspection.get("claims")
    if (inspection.get("kind") != "hardware_snapshot"
            or not isinstance(gpu, dict)
            or gpu.get("status") not in {"complete", "partial", "unavailable"}
            or not isinstance(claims, dict)
            or claims.get("model_gpu_fit_verified") is not False
            or claims.get("runtime_gpu_allocation_measured") is not False):
        raise ValueError()
    if (estimate.get("kind") != "memory_budget_estimate"
            or estimate.get("model_bytes") != 4294967296
            or estimate.get("inference_verified") is not False
            or not isinstance(estimate.get("status"), str)
            or not estimate["status"]):
        raise ValueError()
    if (probe.get("kind") != "cpu_integer_probe"
            or probe.get("iterations") != 10000
            or probe.get("inference_benchmark") is not False):
        raise ValueError()
except (ValueError, TypeError, KeyError):
    raise SystemExit("NodeCaliper demonstration returned inconsistent JSON or claims.")

receipt = {
    "schema_version": 1,
    "kind": "nodecaliper_demo_receipt",
    "status": "passed",
    "hardware_inspection_executed": True,
    "model_bytes_supplied": 4294967296,
    "estimate_status": estimate["status"],
    "cpu_probe_iterations": 10000,
    "real_inference_measured": False,
    "identifying_hardware_details_included": False,
}
print(json.dumps(receipt, separators=(",", ":"), sort_keys=True))
'
