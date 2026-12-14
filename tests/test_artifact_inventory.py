# SPDX-License-Identifier: MPL-2.0
"""Independent standard-library tests for read-only build artifact accounting."""
import importlib.util
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest import mock


MODULE_PATH = Path(__file__).resolve().parents[1] / "scripts" / "artifact_inventory.py"
SPEC = importlib.util.spec_from_file_location("nodecaliper_artifact_inventory", MODULE_PATH)
inventory_module = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(inventory_module)


class ArtifactInventoryTests(unittest.TestCase):
    def test_absent_directories_are_not_errors(self):
        with tempfile.TemporaryDirectory() as directory:
            result = inventory_module.inventory(directory)
            self.assertEqual(result["status"], "complete")
            self.assertEqual(result["kind"], "build_artifact_inventory")
            self.assertEqual(result["categories"]["target"]["status"], "absent")
            self.assertEqual(result["categories"]["out"]["status"], "absent")
            self.assertFalse(result["deletion_performed"])

    def test_counts_files_and_nested_directories_without_touching_content(self):
        with tempfile.TemporaryDirectory() as directory:
            target = Path(directory) / "target"
            nested = target / "check" / "release"
            nested.mkdir(parents=True)
            source = nested / "private-file.txt"
            source.write_bytes(b"12345")
            outside = Path(directory) / "work-not-an-artifact.txt"
            outside.write_bytes(b"private-data")
            result = inventory_module.inventory(directory)
            report = result["categories"]["target"]
            self.assertEqual(report["status"], "complete")
            self.assertEqual(report["directory_count"], 3)
            self.assertEqual(report["file_count"], 1)
            self.assertEqual(report["logical_file_bytes"], 5)
            self.assertEqual(result["categories"]["out"]["status"], "absent")
            encoded = json.dumps(result)
            self.assertNotIn(str(source), encoded)
            self.assertNotIn("private-file.txt", encoded)
            self.assertNotIn("private-data", encoded)
            self.assertFalse(result["host_paths_included"])
            self.assertEqual(source.read_bytes(), b"12345")
            self.assertEqual(outside.read_bytes(), b"private-data")

    def test_regular_file_at_artifact_root_fails_closed(self):
        with tempfile.TemporaryDirectory() as directory:
            (Path(directory) / "target").write_bytes(b"source owned by user")
            result = inventory_module.inventory(directory)
            self.assertEqual(result["status"], "partial")
            self.assertEqual(result["categories"]["target"]["status"], "partial")
            self.assertEqual((Path(directory) / "target").read_bytes(), b"source owned by user")

    def test_read_failure_reports_partial_without_deleting(self):
        with tempfile.TemporaryDirectory() as directory:
            target = Path(directory) / "target"
            target.mkdir()
            file = target / "keep.txt"
            file.write_bytes(b"retain")
            original_scandir = inventory_module.os.scandir

            def blocked_scandir(path):
                if os.fspath(path) == os.fspath(target):
                    raise PermissionError("synthetic access denied")
                return original_scandir(path)

            with mock.patch.object(inventory_module.os, "scandir", side_effect=blocked_scandir):
                result = inventory_module.inventory(directory)
            self.assertEqual(result["status"], "partial")
            self.assertGreater(result["categories"]["target"]["unreadable_entries"], 0)
            self.assertEqual(file.read_bytes(), b"retain")

    def test_never_follows_artifact_link_outside_repository(self):
        with tempfile.TemporaryDirectory() as directory:
            target = Path(directory) / "target"
            target.mkdir()
            outside = Path(directory) / "outside"
            outside.mkdir()
            (outside / "secret.txt").write_bytes(b"do not traverse")
            link = target / "linked"
            try:
                os.symlink(str(outside), str(link), target_is_directory=True)
            except (OSError, NotImplementedError) as exc:
                if os.environ.get("NODECALIPER_REQUIRE_WINDOWS_SYMLINK_TEST") == "1":
                    self.fail("Required symlink fixture unavailable: " + type(exc).__name__)
                self.skipTest("OS account cannot create symlinks")
            result = inventory_module.inventory(directory)
            counted = result["categories"]["target"]
            self.assertEqual(counted["status"], "complete")
            self.assertEqual(counted["file_count"], 0)
            self.assertEqual(counted["skipped_links_or_reparse_points"], 1)
            self.assertEqual((outside / "secret.txt").read_bytes(), b"do not traverse")

    def test_link_as_artifact_root_is_not_followed(self):
        with tempfile.TemporaryDirectory() as directory:
            outside = Path(directory) / "outside"
            outside.mkdir()
            (outside / "keep.txt").write_bytes(b"retain")
            try:
                os.symlink(str(outside), str(Path(directory) / "out"), target_is_directory=True)
            except (OSError, NotImplementedError) as exc:
                if os.environ.get("NODECALIPER_REQUIRE_WINDOWS_SYMLINK_TEST") == "1":
                    self.fail("Required symlink fixture unavailable: " + type(exc).__name__)
                self.skipTest("OS account cannot create symlinks")
            result = inventory_module.inventory(directory)
            self.assertEqual(result["status"], "partial")
            self.assertEqual(result["categories"]["out"]["skipped_links_or_reparse_points"], 1)
            self.assertEqual((outside / "keep.txt").read_bytes(), b"retain")


if __name__ == "__main__":
    unittest.main()
