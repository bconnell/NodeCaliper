#!/usr/bin/env sh
# SPDX-License-Identifier: MPL-2.0
set -eu

cd "$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"

# Abort before building when capacity cannot be established.
free_kib=$(df -Pk . | awk 'NR==2 {print $4}')
case "$free_kib" in
  ''|*[!0-9]*) echo "Cannot verify free disk capacity." >&2; exit 1 ;;
esac
if [ "$free_kib" -lt 1048576 ]; then
  echo "At least 1 GiB of free disk space is required for validation." >&2
  exit 1
fi
if [ ! -r /proc/meminfo ]; then
  echo "Cannot verify available memory and commit headroom." >&2
  exit 1
fi
memory_values=$(awk '
  /^MemAvailable:/ { available = $2 }
  /^CommitLimit:/ { commit_limit = $2 }
  /^Committed_AS:/ { committed = $2 }
  END {
    if (available == "" || commit_limit == "" || committed == "") {
      print "Cannot verify available memory and commit headroom." > "/dev/stderr"
      exit 1
    }
    if (available < 1048576 || commit_limit < committed ||
        commit_limit - committed < 1048576) {
      print "At least 1 GiB of available memory and commit headroom is required." > "/dev/stderr"
      exit 1
    }
    printf "%s %s %s\n", available, commit_limit, committed
  }
' /proc/meminfo) || exit 1
set -- $memory_values
available_kib=$1
commit_limit_kib=$2
committed_kib=$3
printf 'Memory preflight (KiB): available=%s commit_limit=%s committed=%s headroom=%s\n' \
  "$available_kib" "$commit_limit_kib" "$committed_kib" \
  "$((commit_limit_kib - committed_kib))"
export CARGO_BUILD_JOBS=1

if ! command -v git >/dev/null 2>&1; then
  echo "Git is required to identify the exact tested revision." >&2
  exit 1
fi
if [ -n "$(git status --porcelain=v1 --untracked-files=all)" ]; then
  echo "Validation requires a clean Git checkout for reproducible proof." >&2
  exit 1
fi
revision=$(git rev-parse --verify HEAD)
if ! command -v cargo >/dev/null 2>&1 || ! command -v rustc >/dev/null 2>&1; then
  echo "Rust/Cargo is required for local validation." >&2
  exit 1
fi
printf 'NodeCaliper source revision: %s\n' "$revision"
rustc --version
cargo --version

cargo fmt --all -- --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --all-targets --locked -- --test-threads=1
cargo build --release --locked

bin="./target/release/nodecaliper"
test -x "$bin"

inspect_output=$("$bin" inspect --json)
evaluate_output=$("$bin" evaluate --model-bytes 1048576 --json)
probe_output=$("$bin" cpu-probe --iterations 1000 --json)

printf '%s\n' "$inspect_output" | grep -F '"schema_version":1' >/dev/null
printf '%s\n' "$inspect_output" | grep -F '"gpu_inventory":' >/dev/null
printf '%s\n' "$inspect_output" | grep -F '"runtime_gpu_allocation_measured":false' >/dev/null
printf '%s\n' "$evaluate_output" | grep -F '"inference_verified":false' >/dev/null
printf '%s\n' "$probe_output" | grep -F '"inference_benchmark":false' >/dev/null

if command -v python3 >/dev/null 2>&1; then
  printf '%s\n' "$inspect_output" "$evaluate_output" "$probe_output" |
    python3 -c 'import json, sys; records=[json.loads(line) for line in sys.stdin]; assert [x["kind"] for x in records] == ["hardware_snapshot", "memory_budget_estimate", "cpu_integer_probe"]; gpu=records[0].get("gpu_inventory"); assert isinstance(gpu, dict) and gpu.get("status") in {"complete", "partial", "unavailable"} and isinstance(gpu.get("source"), str) and isinstance(gpu.get("adapters"), list) and len(gpu["adapters"]) <= 16; claims=records[0].get("claims", {}); assert claims.get("model_gpu_fit_verified") is False and claims.get("runtime_gpu_allocation_measured") is False'
else
  echo "JSON parser check not run (python3 unavailable); exact schema unit tests remain mandatory."
fi

if "$bin" model-header --file Cargo.toml --json >/dev/null 2>&1; then
  echo "Expected unsupported model header rejection." >&2
  exit 1
fi

if "$bin" model-summary --file Cargo.toml --json >/dev/null 2>&1; then
  echo "Expected unsupported metadata source rejection." >&2
  exit 1
fi

if "$bin" cpu-probe --iterations 5000001 >/dev/null 2>&1; then
  echo "Expected rejection of unbounded iteration count." >&2
  exit 1
fi

echo "NodeCaliper local checks passed for this checkout."
