#!/usr/bin/env sh
# SPDX-License-Identifier: MPL-2.0
# Called by check.sh after its full gate; this stage repeats the capacity check before more compilation.
set -eu

cd "$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"

if [ -z "${CARGO_TARGET_DIR:-}" ] || [ -L "$CARGO_TARGET_DIR" ] || [ ! -d "$CARGO_TARGET_DIR" ]; then
  echo "Package validation requires the existing non-symlink Cargo check target." >&2
  exit 1
fi

package_temp_root=/tmp
free_kib_for_path() {
  free_kib=$(df -Pk "$1" | awk 'NR == 2 {print $4}')
  case "$free_kib" in
    ''|*[!0-9]*) return 1 ;;
  esac
  printf '%s\n' "$free_kib"
}
if ! temp_free_kib=$(free_kib_for_path "$package_temp_root"); then
  echo "Cannot verify free disk capacity for package temporary storage." >&2
  exit 1
fi
if ! target_free_kib=$(free_kib_for_path "$CARGO_TARGET_DIR"); then
  echo "Cannot verify free disk capacity for the Cargo target directory." >&2
  exit 1
fi
if [ "$temp_free_kib" -lt 1048576 ] || [ "$target_free_kib" -lt 1048576 ]; then
  echo "At least 1 GiB of free disk space is required on both package temporary storage and the Cargo target filesystem." >&2
  exit 1
fi
if [ ! -r /proc/meminfo ]; then
  echo "Cannot verify memory and commit headroom before package validation." >&2
  exit 1
fi
memory_values=$(awk '
  /^MemAvailable:/ { available = $2 }
  /^CommitLimit:/ { commit_limit = $2 }
  /^Committed_AS:/ { committed = $2 }
  END {
    if (available == "" || commit_limit == "" || committed == "") {
      print "Cannot verify memory and commit headroom before package validation." > "/dev/stderr"
      exit 1
    }
    if (available < 1048576 || commit_limit < committed ||
        commit_limit - committed < 1048576) {
      print "At least 1 GiB of available memory and commit headroom is required for package validation." > "/dev/stderr"
      exit 1
    }
    printf "%s %s %s\n", available, commit_limit, committed
  }
' /proc/meminfo) || exit 1
set -- $memory_values
available_kib=$1
commit_limit_kib=$2
committed_kib=$3
printf 'Package preflight (KiB): available=%s commit_limit=%s committed=%s headroom=%s temp_disk_free=%s target_disk_free=%s\n' \
  "$available_kib" "$commit_limit_kib" "$committed_kib" \
  "$((commit_limit_kib - committed_kib))" "$temp_free_kib" "$target_free_kib"
if [ -n "$(git status --porcelain=v1 --untracked-files=all)" ]; then
  echo "Package validation requires a clean Git checkout." >&2
  exit 1
fi
# Cargo flattens symlinks into package files; reject them to keep packaging within the checkout.
if git ls-files -s | awk '$1 == "120000" { found = 1 } END { exit !found }'; then
  echo "Source-package validation refuses tracked symlinks because Cargo flattens their targets." >&2
  exit 1
fi

revision=$(git rev-parse --verify HEAD)
package_info=$(cargo metadata --no-deps --format-version 1 --locked |
  python3 -c 'import json, sys; packages=[p for p in json.load(sys.stdin)["packages"] if p["name"] == "nodecaliper"]; assert len(packages) == 1; print(packages[0]["name"], packages[0]["version"])')
set -- $package_info
package_name=$1
package_version=$2

case "$package_name" in
  ''|*[!A-Za-z0-9_-]*) echo "Unexpected Cargo package name." >&2; exit 1 ;;
esac
case "$package_version" in
  ''|*[!A-Za-z0-9.+-]*) echo "Unexpected Cargo package version." >&2; exit 1 ;;
esac

package_work_dir=$(mktemp -d "$package_temp_root/nodecaliper-package.XXXXXXXX")
cleanup_package_work_dir() {
  rm -rf -- "$package_work_dir"
}
trap cleanup_package_work_dir EXIT
trap 'exit 1' HUP INT TERM

package_build_target="$package_work_dir/package-target"
CARGO_TARGET_DIR="$package_build_target" cargo package --locked --no-verify --jobs 1
archive="$package_build_target/package/$package_name-$package_version.crate"
if [ ! -f "$archive" ] || [ -L "$archive" ]; then
  echo "Cargo did not create the expected source package." >&2
  exit 1
fi

unpack_root="$package_work_dir/unpacked"
mkdir "$unpack_root"
python3 - "$archive" "$unpack_root" "$package_name" "$package_version" "$revision" "$PWD" <<'PY'
from pathlib import Path, PurePosixPath
import hashlib
import json
import os
import shutil
import subprocess
import sys
import tarfile

archive_path = Path(sys.argv[1])
unpack_root = Path(sys.argv[2])
package_name, package_version, revision, repository = sys.argv[3:]
top = f"{package_name}-{package_version}"
destination = unpack_root / top
destination.mkdir()

if archive_path.stat().st_size > 64 * 1024 * 1024:
    raise SystemExit("Cargo source package exceeds the 64 MiB validation bound.")

with tarfile.open(archive_path, "r:gz") as package:
    members = package.getmembers()
    if not members or len(members) > 512:
        raise SystemExit("Cargo source package has an invalid or excessive member count.")
    unpacked_bytes = sum(member.size for member in members if member.isfile())
    if unpacked_bytes > 64 * 1024 * 1024:
        raise SystemExit("Cargo source package exceeds the 64 MiB extraction bound.")

    seen = set()
    for member in members:
        raw_name = member.name
        relative = PurePosixPath(raw_name)
        if (relative.is_absolute() or not relative.parts or relative.parts[0] != top
                or ".." in relative.parts or "\\" in raw_name):
            raise SystemExit(f"Unsafe package path: {raw_name!r}")
        normalized = relative.as_posix().rstrip("/")
        if normalized in seen:
            raise SystemExit(f"Duplicate package path: {raw_name!r}")
        seen.add(normalized)

        parts = relative.parts[1:]
        target = destination.joinpath(*parts) if parts else destination
        if member.isdir():
            target.mkdir(parents=True, exist_ok=True)
            continue
        if not member.isfile() or not parts:
            raise SystemExit(f"Unsupported package member type: {raw_name!r}")

        target.parent.mkdir(parents=True, exist_ok=True)
        source = package.extractfile(member)
        if source is None:
            raise SystemExit(f"Unreadable package member: {raw_name!r}")
        with source, target.open("xb") as output:
            shutil.copyfileobj(source, output)
        if target.stat().st_size != member.size:
            raise SystemExit(f"Truncated package member: {raw_name!r}")

archive_names = seen
required = {
    f"{top}/Cargo.toml",
    f"{top}/Cargo.lock",
    f"{top}/README.md",
    f"{top}/LICENSE",
    f"{top}/THIRD-PARTY-NOTICES.md",
    f"{top}/.cargo_vcs_info.json",
}
missing = sorted(required - archive_names)
if missing:
    raise SystemExit(f"Package is missing required files: {missing}")

tracked_licenses = subprocess.check_output(
    ["git", "ls-files", "-z", "--", "third-party-licenses"],
    cwd=repository,
).split(b"\0")
tracked_licenses = [os.fsdecode(path) for path in tracked_licenses if path]
if not tracked_licenses:
    raise SystemExit("No tracked third-party license files were found.")
missing_licenses = sorted(
    f"{top}/{path}" for path in tracked_licenses
    if f"{top}/{path}" not in archive_names
)
if missing_licenses:
    raise SystemExit(f"Package omits tracked license files: {missing_licenses}")

provenance = json.loads((destination / ".cargo_vcs_info.json").read_text(encoding="utf-8"))
if provenance.get("git", {}).get("sha1") != revision:
    raise SystemExit("Package provenance does not match the tested Git revision.")
# Cargo omits this optional field for clean packages; dirty packaging is not enabled.
dirty = provenance.get("git", {}).get("dirty")
if dirty not in (None, False):
    raise SystemExit("Package provenance reports a dirty source checkout.")

digest = hashlib.sha256(archive_path.read_bytes()).hexdigest()
print(
    f"Source package archive inspected: {archive_path.name}; "
    f"{len(members)} entries; {len(tracked_licenses)} third-party license files; "
    f"SHA-256 {digest}; clean checkout revision marker {revision}."
)
PY

package_root="$unpack_root/$package_name-$package_version"
cargo test --all-targets --locked --jobs 1 --manifest-path "$package_root/Cargo.toml" -- --test-threads=1

install_root="$package_work_dir/install"
cargo install --locked --path "$package_root" --jobs 1 --root "$install_root" --target-dir "$CARGO_TARGET_DIR"
installed_binary="$install_root/bin/$package_name"
if [ ! -x "$installed_binary" ]; then
  echo "Cargo did not install the expected NodeCaliper executable." >&2
  exit 1
fi
version_output=$("$installed_binary" --version)
if [ "$version_output" != "$package_name $package_version" ]; then
  echo "Installed executable reported an unexpected version." >&2
  exit 1
fi

inspect_output=$("$installed_binary" inspect --json)
evaluate_output=$("$installed_binary" evaluate --model-bytes 1048576 --json)
NODECALIPER_INSPECT_JSON="$inspect_output" \
NODECALIPER_EVALUATE_JSON="$evaluate_output" \
  python3 - "$package_work_dir" <<'PY'
import json
import os
import sys

temporary_root = sys.argv[1]
records = [
    json.loads(os.environ["NODECALIPER_INSPECT_JSON"]),
    json.loads(os.environ["NODECALIPER_EVALUATE_JSON"]),
]
assert [record["kind"] for record in records] == [
    "hardware_snapshot",
    "memory_budget_estimate",
]
gpu = records[0].get("gpu_inventory")
assert isinstance(gpu, dict)
assert gpu.get("status") in {"complete", "partial", "unavailable"}
assert isinstance(gpu.get("source"), str)
assert isinstance(gpu.get("adapters"), list) and len(gpu["adapters"]) <= 16
claims = records[0].get("claims", {})
assert claims.get("model_gpu_fit_verified") is False
assert claims.get("runtime_gpu_allocation_measured") is False
assert records[1].get("inference_verified") is False
serialized = json.dumps(records)
assert temporary_root not in serialized
PY

if "$installed_binary" model-validate --file "$package_root/Cargo.toml" --json >/dev/null 2>&1; then
  echo "Expected installed executable to reject a non-GGUF package manifest." >&2
  exit 1
fi

echo "Linux extracted source-package tests and installed-executable smoke passed."
