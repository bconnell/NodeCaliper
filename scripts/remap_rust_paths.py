# SPDX-License-Identifier: MPL-2.0
"""Build Cargo rustflags that remove local home and workspace paths from artifacts."""

from __future__ import annotations

import argparse
import json
import os
import sys
from pathlib import Path
from typing import Optional, Sequence


UNIT_SEPARATOR = "\x1f"


def remap_prefixes(repo_root: str, home: Optional[str] = None, cargo_home: Optional[str] = None) -> list[str]:
    candidates = [home or str(Path.home())]
    if cargo_home:
        candidates.append(cargo_home)
    candidates.append(repo_root)

    prefixes: list[str] = []
    seen: set[str] = set()
    for candidate in candidates:
        resolved = str(Path(candidate).expanduser().resolve())
        if UNIT_SEPARATOR in resolved:
            raise ValueError("A path contains Cargo's flag separator.")
        anchor = Path(resolved).anchor
        if resolved == anchor:
            continue
        key = os.path.normcase(resolved)
        if key not in seen:
            seen.add(key)
            prefixes.append(resolved)

    # Rust applies the last matching remapping, so more specific prefixes win.
    prefixes.sort(key=len)
    if not prefixes:
        raise ValueError("No safe path prefix is available to remap.")
    return prefixes


def encoded_rustflags(
    existing_encoded: Optional[str],
    existing_flags: Optional[str],
    prefixes: Sequence[str],
) -> str:
    if existing_encoded is not None:
        flags = [flag for flag in existing_encoded.split(UNIT_SEPARATOR) if flag]
    elif existing_flags is not None:
        # Cargo documents RUSTFLAGS as whitespace-separated; encoded flags preserve spaces.
        flags = existing_flags.split()
    else:
        flags = []

    for prefix in sorted(set(prefixes), key=len):
        if not prefix or UNIT_SEPARATOR in prefix:
            raise ValueError("A path prefix cannot be encoded safely.")
        flags.append(f"--remap-path-prefix={prefix}=.")
    if not flags:
        raise ValueError("No compiler flags or path prefixes were provided.")
    return UNIT_SEPARATOR.join(flags)


def json_output(rustflags: str) -> str:
    """Return an object wrapper that PowerShell 5.1 can decode without array flattening."""
    return json.dumps({"encoded_rustflags": rustflags})


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--repo-root", required=True)
    parser.add_argument("--format", choices=("encoded", "json"), default="encoded")
    args = parser.parse_args()
    try:
        prefixes = remap_prefixes(
            args.repo_root,
            cargo_home=os.environ.get("CARGO_HOME"),
        )
        rustflags = encoded_rustflags(
            os.environ.get("CARGO_ENCODED_RUSTFLAGS"),
            os.environ.get("RUSTFLAGS"),
            prefixes,
        )
    except (OSError, RuntimeError, ValueError):
        print("Cannot prepare safe Rust path remapping flags.", file=sys.stderr)
        return 1

    output = json_output(rustflags) if args.format == "json" else rustflags
    sys.stdout.write(output)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
