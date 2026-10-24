#!/usr/bin/env sh
# SPDX-License-Identifier: MPL-2.0
set -eu

if ! command -v cargo >/dev/null 2>&1; then
  echo "Rust/Cargo is required for local validation." >&2
  exit 1
fi

cargo fmt --all -- --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --all-targets --locked
cargo build --release --locked

bin="./target/release/nodecaliper"
test -x "$bin"

inspect_output=$("$bin" inspect --json)
evaluate_output=$("$bin" evaluate --model-bytes 1048576 --json)
probe_output=$("$bin" cpu-probe --iterations 1000 --json)

printf '%s\n' "$inspect_output" | grep -F '"schema_version":1' >/dev/null
printf '%s\n' "$evaluate_output" | grep -F '"inference_verified":false' >/dev/null
printf '%s\n' "$probe_output" | grep -F '"inference_benchmark":false' >/dev/null

if command -v python3 >/dev/null 2>&1; then
  printf '%s\n' "$inspect_output" "$evaluate_output" "$probe_output" |
    python3 -c 'import json, sys; records=[json.loads(line) for line in sys.stdin]; assert [x["kind"] for x in records] == ["hardware_snapshot", "memory_budget_estimate", "cpu_integer_probe"]'
else
  echo "JSON parser check not run (python3 unavailable); exact schema unit tests remain mandatory."
fi

if "$bin" cpu-probe --iterations 5000001 >/dev/null 2>&1; then
  echo "Expected rejection of unbounded iteration count." >&2
  exit 1
fi

echo "NodeCaliper local checks passed for this checkout."
