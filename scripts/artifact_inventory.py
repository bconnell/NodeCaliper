#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Read-only, repository-scoped inventory of generated NodeCaliper artifacts.

This tool counts logical file bytes, not allocated disk blocks. It never
deletes files, follows links/reparse points or prints host-specific paths.
"""
import json
import os
from pathlib import Path
import stat
import sys


ARTIFACT_DIRECTORIES = ("target", "out")
WINDOWS_REPARSE_FLAG = getattr(stat, "FILE_ATTRIBUTE_REPARSE_POINT", 0x400)


def is_link_or_reparse(info):
    return stat.S_ISLNK(info.st_mode) or bool(
        getattr(info, "st_file_attributes", 0) & WINDOWS_REPARSE_FLAG
    )


def inventory_directory(path):
    result = {
        "status": "absent",
        "logical_file_bytes": 0,
        "file_count": 0,
        "directory_count": 0,
        "skipped_links_or_reparse_points": 0,
        "unreadable_entries": 0,
    }

    try:
        root_info = os.stat(path, follow_symlinks=False)
    except FileNotFoundError:
        return result
    except OSError:
        result["status"] = "partial"
        result["unreadable_entries"] += 1
        return result

    if is_link_or_reparse(root_info):
        result["status"] = "partial"
        result["skipped_links_or_reparse_points"] += 1
        return result
    if not stat.S_ISDIR(root_info.st_mode):
        result["status"] = "partial"
        result["unreadable_entries"] += 1
        return result

    result["status"] = "complete"
    pending = [path]
    while pending:
        directory = pending.pop()
        result["directory_count"] += 1
        try:
            with os.scandir(directory) as entries:
                for entry in entries:
                    try:
                        info = entry.stat(follow_symlinks=False)
                    except OSError:
                        result["unreadable_entries"] += 1
                        continue
                    if is_link_or_reparse(info):
                        result["skipped_links_or_reparse_points"] += 1
                    elif stat.S_ISDIR(info.st_mode):
                        pending.append(entry.path)
                    elif stat.S_ISREG(info.st_mode):
                        result["file_count"] += 1
                        result["logical_file_bytes"] += info.st_size
                    else:
                        result["unreadable_entries"] += 1
        except OSError:
            result["unreadable_entries"] += 1

    if result["unreadable_entries"]:
        result["status"] = "partial"
    return result


def inventory(repo_root):
    repo_root = Path(repo_root)
    categories = {
        name: inventory_directory(str(repo_root / name))
        for name in ARTIFACT_DIRECTORIES
    }
    return {
        "schema_version": 1,
        "kind": "build_artifact_inventory",
        "scope": "repository target and out directories only",
        "status": (
            "partial" if any(item["status"] == "partial" for item in categories.values())
            else "complete"
        ),
        "categories": categories,
        "deletion_performed": False,
        "host_paths_included": False,
        "size_semantics": "logical file bytes; not allocated disk blocks",
    }


def main():
    # Only the location of this checked-in script selects the repository.
    # No command-line path can accidentally expand the audit scope.
    repo_root = Path(__file__).resolve().parent.parent
    result = inventory(repo_root)
    print(json.dumps(result, sort_keys=True, separators=(",", ":")))
    return 0 if result["status"] == "complete" else 1


if __name__ == "__main__":
    sys.exit(main())
