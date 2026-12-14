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

target_directory=target
if [ -L "$target_directory" ] ||
   { [ -e "$target_directory" ] && [ ! -d "$target_directory" ]; }; then
  echo "Build target must be a non-symlink directory." >&2
  exit 1
fi
if [ ! -d "$target_directory" ]; then
  mkdir "$target_directory"
fi
check_target="$target_directory/check"
if [ -L "$check_target" ] ||
   { [ -e "$check_target" ] && [ ! -d "$check_target" ]; }; then
  echo "Isolated check target must be a non-symlink directory." >&2
  exit 1
fi
if [ ! -d "$check_target" ]; then
  mkdir "$check_target"
fi
export CARGO_TARGET_DIR="$check_target"

revision=$(git rev-parse --verify HEAD)
if ! command -v cargo >/dev/null 2>&1 || ! command -v rustc >/dev/null 2>&1; then
  echo "Rust/Cargo is required for local validation." >&2
  exit 1
fi
if ! command -v python3 >/dev/null 2>&1; then
  echo "Python 3.8 or newer is required for bounded fixtures and native package validation." >&2
  exit 1
fi
if ! python3 -c 'import sys; raise SystemExit(0 if sys.version_info >= (3, 8) else 1)'; then
  echo "Python 3.8 or newer is required for bounded fixtures and native package validation." >&2
  exit 1
fi
encoded_rustflags=$(python3 scripts/remap_rust_paths.py --repo-root "$(pwd -P)" --format encoded) || {
  echo "Cannot prepare safe Rust path remapping flags." >&2
  exit 1
}
if [ -z "$encoded_rustflags" ]; then
  echo "Cannot prepare safe Rust path remapping flags." >&2
  exit 1
fi
export CARGO_ENCODED_RUSTFLAGS="$encoded_rustflags"
printf 'NodeCaliper source revision: %s\n' "$revision"
rustc --version
cargo --version
python3 -B tests/test_package_binary.py
python3 -B tests/test_artifact_inventory.py

cargo fmt --all -- --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --all-targets --locked -- --test-threads=1
cargo build --release --locked

bin="$check_target/release/nodecaliper"
test -x "$bin"
NODECALIPER_GUI_BINARY="$(pwd)/$bin" python3 -B tests/test_gui.py
echo 'Local browser GUI tests and real CLI smoke passed.'

inspect_output=$("$bin" inspect --json)
evaluate_output=$("$bin" evaluate --model-bytes 1048576 --json)
probe_output=$("$bin" cpu-probe --iterations 1000 --json)

printf '%s\n' "$inspect_output" | grep -F '"schema_version":1' >/dev/null
printf '%s\n' "$inspect_output" | grep -F '"gpu_inventory":' >/dev/null
printf '%s\n' "$inspect_output" | grep -F '"runtime_gpu_allocation_measured":false' >/dev/null
printf '%s\n' "$evaluate_output" | grep -F '"inference_verified":false' >/dev/null
printf '%s\n' "$probe_output" | grep -F '"inference_benchmark":false' >/dev/null

printf '%s\n' "$inspect_output" "$evaluate_output" "$probe_output" |
  python3 -c 'import json, sys; records=[json.loads(line) for line in sys.stdin]; assert [x["kind"] for x in records] == ["hardware_snapshot", "memory_budget_estimate", "cpu_integer_probe"]; gpu=records[0].get("gpu_inventory"); assert isinstance(gpu, dict) and gpu.get("status") in {"complete", "partial", "unavailable"} and isinstance(gpu.get("source"), str) and isinstance(gpu.get("adapters"), list); claims=records[0].get("claims", {}); assert claims.get("model_gpu_fit_verified") is False and claims.get("runtime_gpu_allocation_measured") is False'

# Exercise the same privacy-safe demonstration that reviewers can run.
demo_receipt=$(sh scripts/demo.sh "./$bin")
printf '%s\n' "$demo_receipt" | python3 -c 'import json, sys; receipt=json.load(sys.stdin); assert receipt.get("kind") == "nodecaliper_demo_receipt" and receipt.get("status") == "passed" and receipt.get("real_inference_measured") is False and receipt.get("identifying_hardware_details_included") is False'
echo 'Privacy-safe Linux reviewer demonstration passed.'

if "$bin" model-header --file Cargo.toml --json >/dev/null 2>&1; then
  echo "Expected unsupported model header rejection." >&2
  exit 1
fi

# Create a bounded GGUF fixture only in Cargo's isolated check target directory.
fixture_path=$(python3 - <<'PY'
from pathlib import Path
import struct
import os
import tempfile

target = Path(os.environ["CARGO_TARGET_DIR"])
def gguf_string(value):
    encoded = value.encode("ascii")
    return struct.pack("<Q", len(encoded)) + encoded

data = bytearray(b"GGUF")
data.extend(struct.pack("<IQQ", 3, 1, 2))
for key, value in (("general.name", "not-for-public-report"),
                   ("general.architecture", "llama")):
    data.extend(gguf_string(key))
    data.extend(struct.pack("<I", 8))
    data.extend(gguf_string(value))
data.extend(gguf_string("private.tensor.name"))
data.extend(struct.pack("<IQIQ", 1, 32, 2, 0))
data.extend(bytes((-len(data)) % 32))
data.extend(bytes(range(1, 19)))
with tempfile.NamedTemporaryFile(prefix="nodecaliper-smoke-", suffix=".gguf",
                                 dir=target, delete=False) as fixture:
    fixture.write(data)
    print(fixture.name)
PY
)
cleanup_fixture() {
  rm -f "$fixture_path"
}
trap cleanup_fixture 0
trap 'cleanup_fixture; exit 1' HUP INT TERM

summary_output=$("$bin" model-summary --file "$fixture_path" --json)
validation_output=$("$bin" model-validate --file "$fixture_path" --json)
printf '%s\n' "$summary_output" "$validation_output" |
  NODECALIPER_FIXTURE_PATH="$fixture_path" python3 -c 'import json, os, sys; summary, validation=[json.loads(line) for line in sys.stdin]; assert summary["kind"] == "model_metadata_summary" and summary["metadata_scan_complete"] is True and summary["contents_validated"] is False; assert validation["kind"] == "gguf_structure_validation" and validation["metadata_entries_scanned"] == 2 and validation["tensor_count_declared"] == 1 and validation["tensor_entries_scanned"] == 1 and validation["structure_validated"] is True; assert validation["tensor_payloads_read"] is False and validation["contents_validated"] is False and validation["runtime_compatibility_verified"] is False; assert validation["tensor_data_offset_bytes"] % validation["alignment_bytes"] == 0; text=json.dumps([summary, validation]); assert "not-for-public-report" not in text and "private.tensor.name" not in text and os.environ["NODECALIPER_FIXTURE_PATH"] not in text'
echo "Positive tests passed: GGUF metadata redaction and bounded tensor structure"

if "$bin" model-summary --file Cargo.toml --json >/dev/null 2>&1; then
  echo "Expected unsupported metadata source rejection." >&2
  exit 1
fi

if "$bin" model-validate --file Cargo.toml --json >/dev/null 2>&1; then
  echo "Expected unsupported GGUF structure source rejection." >&2
  exit 1
fi

if "$bin" cpu-probe --iterations 5000001 >/dev/null 2>&1; then
  echo "Expected rejection of unbounded iteration count." >&2
  exit 1
fi

sh scripts/check-package.sh
python3 scripts/package-binary.py
echo "NodeCaliper local checks passed for this checkout."
