# SPDX-License-Identifier: MPL-2.0
"""Focused package archive and extraction regression tests."""

from __future__ import annotations

import hashlib
import io
import json
import os
import re
import runpy
import stat
import tarfile
import tempfile
import unittest
import warnings
import zipfile
from pathlib import Path
from urllib.parse import unquote, urlsplit
from unittest.mock import patch


REPO_ROOT = Path(__file__).resolve().parent.parent
PACKAGE_API = runpy.run_path(str(REPO_ROOT / "scripts" / "package-binary.py"))
PackageError = PACKAGE_API["PackageError"]
PACKAGE_ROOT_NAME = "nodecaliper-test-x86_64-unknown-linux-gnu"
REMAP_API = runpy.run_path(str(REPO_ROOT / "scripts" / "remap_rust_paths.py"))


class NativePackageArchiveTests(unittest.TestCase):
    def setUp(self) -> None:
        target_value = os.environ.get("CARGO_TARGET_DIR")
        if not target_value:
            self.fail("CARGO_TARGET_DIR must point inside the repository target directory.")
        target_dir = Path(target_value)
        if not target_dir.is_absolute():
            target_dir = REPO_ROOT / target_dir
        target_dir = target_dir.resolve(strict=True)
        target_base = (REPO_ROOT / "target").resolve(strict=True)
        try:
            target_dir.relative_to(target_base)
        except ValueError:
            self.fail("CARGO_TARGET_DIR must remain below the repository target directory.")
        self._temporary = tempfile.TemporaryDirectory(
            prefix="nodecaliper-package-test-", dir=str(target_dir)
        )
        self.addCleanup(self._temporary.cleanup)
        self.root = Path(self._temporary.name)
        self.stage = self.root / "stage"
        self.stage.mkdir()
        (self.stage / "README.md").write_text("synthetic package test\n", encoding="utf-8")
        executable = self.stage / "nodecaliper"
        executable.write_bytes(b"synthetic executable bytes")
        executable.chmod(0o755)
        PACKAGE_API["write_manifest"](self.stage)
        self.files = PACKAGE_API["package_files"](self.stage)
        self.relative_files = {relative for relative, _, _ in self.files}
        self.archive_entries = {
            f"{PACKAGE_ROOT_NAME}/{relative}" for relative in self.relative_files
        }

    def test_release_executable_rejects_absolute_user_home_paths(self) -> None:
        executable = self.stage / ("nodecaliper.exe" if os.name == "nt" else "nodecaliper")
        for path in (
            b"C:\\Users\\reviewer\\.cargo\\registry\\src\\crate.rs",
            b"/home/reviewer/.cargo/registry/src/crate.rs",
        ):
            with self.subTest(path_kind=path[:1]), self.assertRaises(PackageError) as error:
                # Start a few bytes before the scanner's 64 KiB chunk boundary.
                executable.write_bytes(b"x" * (64 * 1024 - 4) + path)
                PACKAGE_API["verify_executable_paths"](executable)
            self.assertNotIn(b"reviewer", str(error.exception).encode("utf-8"))
        executable.write_bytes(b"ordinary release executable bytes")
        PACKAGE_API["verify_executable_paths"](executable)

    def test_path_remapping_preserves_existing_cargo_flags(self) -> None:
        encoded = REMAP_API["encoded_rustflags"](
            "-C opt-level=2\x1f-D warnings",
            "-C opt-level=1",
            ["C:\\Users\\reviewer", "C:\\Users\\reviewer\\source\\NodeCaliper"],
        )
        flags = encoded.split("\x1f")
        self.assertEqual(flags[:3], ["-C opt-level=2", "-D warnings", "--remap-path-prefix=C:\\Users\\reviewer=."])
        self.assertEqual(flags[3], "--remap-path-prefix=C:\\Users\\reviewer\\source\\NodeCaliper=.")

    def test_path_remapping_json_output_is_power_shell_compatible(self) -> None:
        encoded = REMAP_API["encoded_rustflags"](
            None,
            None,
            ["/home/reviewer", "/workspace/NodeCaliper"],
        )
        self.assertEqual(
            json.loads(REMAP_API["json_output"](encoded)),
            {"encoded_rustflags": encoded},
        )

    def test_path_remapping_converts_whitespace_rustflags_to_encoded_form(self) -> None:
        encoded = REMAP_API["encoded_rustflags"](
            None,
            "-C opt-level=2 -D warnings",
            ["/home/reviewer", "/workspace/NodeCaliper"],
        )
        self.assertEqual(
            encoded.split("\x1f"),
            [
                "-C",
                "opt-level=2",
                "-D",
                "warnings",
                "--remap-path-prefix=/home/reviewer=.",
                "--remap-path-prefix=/workspace/NodeCaliper=.",
            ],
        )

    def test_release_directory_link_cannot_redirect_executable_launch(self) -> None:
        target_dir = self.root / "redirected-target"
        target_dir.mkdir()
        outside_release = self.root / "outside-release"
        outside_release.mkdir()
        executable_name = "nodecaliper.exe" if os.name == "nt" else "nodecaliper"
        outside_binary = outside_release / executable_name
        outside_binary.write_bytes(b"synthetic external executable")
        release_link = target_dir / "release"
        try:
            release_link.symlink_to(outside_release, target_is_directory=True)
        except (OSError, NotImplementedError):
            if os.name == "nt" and os.environ.get("NODECALIPER_REQUIRE_WINDOWS_SYMLINK_TEST") != "1":
                self.skipTest("Windows did not grant directory-symlink creation")
            raise

        expected_target = (
            "x86_64-pc-windows-msvc" if os.name == "nt" else "x86_64-unknown-linux-gnu"
        )
        attempted_launches: list[Path] = []
        original_run_checked = PACKAGE_API["run_checked"]

        def record_launch(command, label, cwd, timeout=10):
            if label == "Rust target identification":
                return f"rustc\nhost: {expected_target}\n"
            if label == "Rust version identification":
                return "rustc 1.96.0"
            if label == "Cargo version identification":
                return "cargo 1.96.0"
            if label == "Git revision identification":
                return "a" * 40
            if label == "Clean checkout verification":
                return ""
            if label == "Release executable version smoke":
                attempted_launches.append(Path(command[0]).resolve())
                raise PackageError("test stopped before running the redirected executable")
            raise AssertionError(f"Unexpected package command: {label}")

        PACKAGE_API["run_checked"] = record_launch
        try:
            with patch.dict(os.environ, {"CARGO_TARGET_DIR": str(target_dir)}):
                with self.assertRaises(PackageError) as error:
                    PACKAGE_API["main"]()
        finally:
            PACKAGE_API["run_checked"] = original_run_checked

        self.assertEqual(attempted_launches, [])
        self.assertIn("release directory", str(error.exception).lower())

    def test_source_stage_contains_required_documents_and_all_tracked_licenses(self) -> None:
        stage = self.root / "source-stage"
        stage.mkdir()
        executable = self.root / ("nodecaliper.exe" if os.name == "nt" else "nodecaliper")
        executable.write_bytes(b"synthetic executable bytes")
        licenses = PACKAGE_API["tracked_license_files"](REPO_ROOT)
        PACKAGE_API["copy_package_files"](REPO_ROOT, stage, executable, licenses)
        files = PACKAGE_API["package_files"](stage)
        names = {relative for relative, _, _ in files}
        expected = set(PACKAGE_API["STATIC_PACKAGE_FILES"]) | set(licenses)
        expected.add("nodecaliper.exe" if os.name == "nt" else "nodecaliper")
        self.assertEqual(names, expected)
        self.assertEqual(sum(name.startswith("third-party-licenses/") for name in names), len(licenses))

    def test_packaged_markdown_links_resolve_within_package(self) -> None:
        package_stage = self.root / "linked-doc-stage"
        package_stage.mkdir()
        executable = self.root / ("nodecaliper.exe" if os.name == "nt" else "nodecaliper")
        executable.write_bytes(b"synthetic executable bytes")
        licenses = PACKAGE_API["tracked_license_files"](REPO_ROOT)
        PACKAGE_API["copy_package_files"](REPO_ROOT, package_stage, executable, licenses)
        included = {relative for relative, _, _ in PACKAGE_API["package_files"](package_stage)}
        package_root = package_stage.resolve()
        for relative in sorted(path for path in included if path.lower().endswith(".md")):
            source = package_stage / relative
            content = source.read_text(encoding="utf-8")
            for match in re.finditer(r"!?\[[^\]]*\]\(([^)]+)\)", content):
                destination = match.group(1).strip().split(None, 1)[0].strip("<>")
                parsed = urlsplit(destination)
                if parsed.scheme or parsed.netloc or not parsed.path:
                    continue

                target = (source.parent / unquote(parsed.path)).resolve(strict=True)
                try:
                    target_relative = target.relative_to(package_root).as_posix()
                except ValueError:
                    self.fail(f"Markdown link escapes the package: {relative} -> {destination}")
                if target.is_dir():
                    prefix = f"{target_relative}/" if target_relative else ""
                    self.assertTrue(
                        any(path.startswith(prefix) for path in included),
                        f"Markdown link points outside the package: {relative} -> {destination}",
                    )
                else:
                    self.assertIn(
                        target_relative,
                        included,
                        f"Markdown link points outside the package: {relative} -> {destination}",
                    )

    def test_zip_round_trip_manifest_and_deterministic_metadata(self) -> None:
        first = self.root / "first.zip"
        second = self.root / "second.zip"
        PACKAGE_API["write_zip"](first, PACKAGE_ROOT_NAME, self.files)
        PACKAGE_API["write_zip"](second, PACKAGE_ROOT_NAME, self.files)
        self.assertEqual(
            hashlib.sha256(first.read_bytes()).digest(), hashlib.sha256(second.read_bytes()).digest()
        )

        output = self.root / "zip-output"
        output.mkdir()
        PACKAGE_API["extract_zip"](first, output, PACKAGE_ROOT_NAME, self.archive_entries)
        extracted = output / PACKAGE_ROOT_NAME
        PACKAGE_API["verify_manifest"](extracted, self.relative_files)
        self.assertEqual(
            (extracted / "nodecaliper").read_bytes(), (self.stage / "nodecaliper").read_bytes()
        )
        (extracted / "nodecaliper").write_bytes(b"modified after extraction")
        with self.assertRaises(PackageError):
            PACKAGE_API["verify_manifest"](extracted, self.relative_files)

    def test_tar_round_trip_manifest_and_deterministic_metadata(self) -> None:
        first = self.root / "first.tar.gz"
        second = self.root / "second.tar.gz"
        PACKAGE_API["write_tar_gz"](first, PACKAGE_ROOT_NAME, self.files)
        PACKAGE_API["write_tar_gz"](second, PACKAGE_ROOT_NAME, self.files)
        self.assertEqual(
            hashlib.sha256(first.read_bytes()).digest(), hashlib.sha256(second.read_bytes()).digest()
        )

        output = self.root / "tar-output"
        output.mkdir()
        PACKAGE_API["extract_tar_gz"](first, output, PACKAGE_ROOT_NAME, self.archive_entries)
        extracted = output / PACKAGE_ROOT_NAME
        PACKAGE_API["verify_manifest"](extracted, self.relative_files)
        self.assertEqual(
            (extracted / "nodecaliper").read_bytes(), (self.stage / "nodecaliper").read_bytes()
        )
        if os.name != "nt":
            self.assertTrue(stat.S_IMODE((extracted / "nodecaliper").stat().st_mode) & 0o111)

    def test_archive_paths_reject_traversal_and_platform_specific_names(self) -> None:
        for unsafe in (
            "../outside",
            "/absolute",
            "C:/outside",
            "folder\\child",
            "folder//child",
            "folder/./child",
            "./folder/child",
            "folder/item:stream",
        ):
            with self.subTest(path=unsafe), self.assertRaises(PackageError):
                PACKAGE_API["safe_relative_path"](unsafe)

    def test_extraction_refuses_oversized_members_before_writing(self) -> None:
        destination = self.root / "oversized"
        total = [0]
        with self.assertRaises(PackageError):
            PACKAGE_API["copy_bounded"](
                io.BytesIO(b""), destination, PACKAGE_API["MAX_FILE_BYTES"] + 1, total
            )
        self.assertFalse(destination.exists())

    def test_zip_rejects_duplicate_members(self) -> None:
        path = self.root / "duplicate.zip"
        member = f"{PACKAGE_ROOT_NAME}/nodecaliper"
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            with zipfile.ZipFile(path, "w") as archive:
                archive.writestr(member, b"first")
                archive.writestr(member, b"second")
        output = self.root / "duplicate-output"
        output.mkdir()
        with self.assertRaises(PackageError):
            PACKAGE_API["extract_zip"](path, output, PACKAGE_ROOT_NAME, {member})

    def test_zip_rejects_link_members(self) -> None:
        path = self.root / "link.zip"
        member = f"{PACKAGE_ROOT_NAME}/nodecaliper"
        info = zipfile.ZipInfo(member)
        info.create_system = 3
        info.external_attr = (stat.S_IFLNK | 0o777) << 16
        with zipfile.ZipFile(path, "w") as archive:
            archive.writestr(info, "../../outside")
        output = self.root / "link-output"
        output.mkdir()
        with self.assertRaises(PackageError):
            PACKAGE_API["extract_zip"](path, output, PACKAGE_ROOT_NAME, {member})

    def test_zip_rejects_path_traversal_members(self) -> None:
        path = self.root / "traversal.zip"
        member = f"{PACKAGE_ROOT_NAME}/../../outside"
        with zipfile.ZipFile(path, "w") as archive:
            archive.writestr(member, b"outside")
        output = self.root / "traversal-output"
        output.mkdir()
        with self.assertRaises(PackageError):
            PACKAGE_API["extract_zip"](path, output, PACKAGE_ROOT_NAME, {member})
        self.assertFalse((self.root / "outside").exists())

    def test_tar_rejects_link_members(self) -> None:
        path = self.root / "link.tar.gz"
        member = f"{PACKAGE_ROOT_NAME}/nodecaliper"
        info = tarfile.TarInfo(member)
        info.type = tarfile.SYMTYPE
        info.linkname = "../../outside"
        with tarfile.open(path, "w:gz") as archive:
            archive.addfile(info)
        output = self.root / "tar-link-output"
        output.mkdir()
        with self.assertRaises(PackageError):
            PACKAGE_API["extract_tar_gz"](path, output, PACKAGE_ROOT_NAME, {member})


if __name__ == "__main__":
    unittest.main()
