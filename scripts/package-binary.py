#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Build and exercise a validation-only native NodeCaliper package."""

from __future__ import annotations

import gzip
import hashlib
import json
import os
import platform
import re
import shutil
import stat
import subprocess
import sys
import tarfile
import tempfile
import zipfile
from pathlib import Path, PurePosixPath


MIN_PYTHON = (3, 8)
MAX_FILES = 512
MAX_FILE_BYTES = 512 * 1024 * 1024
MAX_TOTAL_BYTES = 512 * 1024 * 1024
MAX_ARCHIVE_BYTES = 512 * 1024 * 1024
STATIC_PACKAGE_FILES = (
    "README.md",
    "CONTRIBUTING.md",
    "LICENSE",
    "SECURITY.md",
    "THIRD-PARTY-NOTICES.md",
    "docs/ARCHITECTURE.md",
    "docs/DEMO.md",
    "docs/GUI.md",
    "gui/index.html",
    "gui/app.css",
    "gui/app.js",
    "scripts/gui.py",
    "scripts/launch-gui.ps1",
    "docs/DEPENDENCY-LICENSE-AUDIT.md",
    "docs/INSTALLATION.md",
    "docs/MODEL_FORMATS.md",
    "docs/PRIVACY_VERIFICATION.md",
    "docs/RELEASE_ACCEPTANCE.md",
    "docs/ROADMAP.md",
    "docs/VALIDATION.md",
)
REPARSE_POINT = 0x400


class PackageError(RuntimeError):
    pass


def run_checked(command: list[str], label: str, cwd: Path, timeout: int = 10) -> str:
    try:
        result = subprocess.run(
            command,
            cwd=str(cwd),
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=timeout,
            check=False,
            shell=False,
        )
    except (OSError, subprocess.TimeoutExpired) as exc:
        raise PackageError(f"{label} could not complete within its bounded launch.") from exc
    if result.returncode != 0:
        raise PackageError(f"{label} exited with code {result.returncode}.")
    return result.stdout


def is_reparse_or_link(path: Path) -> bool:
    info = path.lstat()
    return stat.S_ISLNK(info.st_mode) or bool(
        getattr(info, "st_file_attributes", 0) & REPARSE_POINT
    )


def safe_relative_path(value: str) -> PurePosixPath:
    path = PurePosixPath(value)
    if (
        not value
        or any(part in ("", ".", "..") for part in value.split("/"))
        or "\\" in value
        or "\x00" in value
        or any(ord(character) < 0x20 or ord(character) == 0x7F for character in value)
        or any(":" in part for part in value.split("/"))
        or path.is_absolute()
        or any(part in ("", ".", "..") for part in path.parts)
        or (path.parts and re.match(r"^[A-Za-z]:", path.parts[0]))
    ):
        raise PackageError("Package contains an unsafe archive path.")
    return path


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as source:
        for chunk in iter(lambda: source.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def copy_bounded(source, destination: Path, expected_size: int, total: list[int]) -> None:
    if expected_size < 0 or expected_size > MAX_FILE_BYTES:
        raise PackageError("Package member exceeds the per-file extraction bound.")
    copied = 0
    with destination.open("xb") as output:
        while True:
            chunk = source.read(64 * 1024)
            if not chunk:
                break
            copied += len(chunk)
            total[0] += len(chunk)
            if copied > expected_size or total[0] > MAX_TOTAL_BYTES:
                raise PackageError("Package exceeds the bounded extraction size.")
            output.write(chunk)
    if copied != expected_size:
        raise PackageError("Package member ended before its declared length.")


def resolve_release_executable(target_dir: Path, executable_name: str) -> Path:
    release_directory = target_dir / "release"
    binary_path = release_directory / executable_name
    try:
        if is_reparse_or_link(release_directory) or not release_directory.is_dir():
            raise PackageError("The Cargo release directory must be a regular directory.")
        resolved_release = release_directory.resolve(strict=True)
        if resolved_release.parent != target_dir:
            raise PackageError("The Cargo release directory resolves outside its build target.")
        if is_reparse_or_link(binary_path) or not binary_path.is_file():
            raise PackageError("The expected regular release executable was not found.")
        binary = binary_path.resolve(strict=True)
        if binary.parent != resolved_release:
            raise PackageError("The release executable resolves outside the Cargo release directory.")
        binary_size = binary.stat().st_size
        if binary_size <= 0 or binary_size > MAX_FILE_BYTES:
            raise PackageError("The release executable is empty or exceeds the package bound.")
    except PackageError:
        raise
    except (OSError, RuntimeError) as exc:
        raise PackageError("The Cargo release executable could not be verified.") from exc
    return binary


PERSONAL_HOME_PATH_PATTERNS = (
    re.compile(rb"(?i)[A-Z]:[\\/]Users[\\/][^\\/\x00\s<>\"']+"),
    re.compile(rb"(?i)/(?:home|Users)/[^/\x00\s<>\"']+"),
)


def verify_executable_paths(binary: Path) -> None:
    """Reject native package executables that retain an absolute user-home path."""
    overlap = b""
    try:
        with binary.open("rb") as source:
            for chunk in iter(lambda: source.read(64 * 1024), b""):
                data = overlap + chunk
                if any(pattern.search(data) for pattern in PERSONAL_HOME_PATH_PATTERNS):
                    raise PackageError(
                        "The release executable embeds an absolute user-home path; "
                        "Rust path remapping is required before packaging."
                    )
                overlap = data[-512:]
    except PackageError:
        raise
    except OSError as exc:
        raise PackageError("The release executable could not be scanned for local paths.") from exc


def tracked_license_files(repo: Path) -> list[str]:
    try:
        result = subprocess.run(
            ["git", "ls-files", "-z", "--", "third-party-licenses"],
            cwd=str(repo),
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            timeout=10,
            check=False,
            shell=False,
        )
    except (OSError, subprocess.TimeoutExpired) as exc:
        raise PackageError("Tracked dependency notices could not be enumerated.") from exc
    if result.returncode != 0:
        raise PackageError("Tracked dependency notices could not be enumerated.")
    files = [os.fsdecode(item) for item in result.stdout.split(b"\0") if item]
    if not files:
        raise PackageError("No tracked third-party license files were found.")
    return files


def copy_package_files(repo: Path, stage: Path, binary: Path, licenses: list[str]) -> None:
    files = [*STATIC_PACKAGE_FILES, *licenses]
    if len(set(files)) != len(files):
        raise PackageError("The package source list contains duplicate paths.")
    if len(files) + 3 > MAX_FILES:
        raise PackageError("Package source file count exceeds the configured bound.")

    validated_sources: list[tuple[str, Path]] = []
    total_bytes = binary.stat().st_size
    if total_bytes > MAX_FILE_BYTES or total_bytes > MAX_TOTAL_BYTES:
        raise PackageError("The release executable exceeds the configured package bound.")
    for relative in files:
        safe_relative_path(relative)
        source = repo.joinpath(*PurePosixPath(relative).parts)
        if not source.is_file() or is_reparse_or_link(source):
            raise PackageError("A required package file is missing or is not a regular file.")
        resolved_source = source.resolve(strict=True)
        try:
            resolved_source.relative_to(repo)
        except ValueError as exc:
            raise PackageError("A package source resolves outside the repository.") from exc
        parent = source.parent
        while parent != repo:
            if is_reparse_or_link(parent):
                raise PackageError("A package source passes through a link or reparse point.")
            parent = parent.parent
        source_info = source.stat()
        if source_info.st_size > MAX_FILE_BYTES:
            raise PackageError("A package source file exceeds the configured size bound.")
        total_bytes += source_info.st_size
        if total_bytes > MAX_TOTAL_BYTES:
            raise PackageError("Package sources exceed the configured total-size bound.")
        validated_sources.append((relative, source))

    for relative, source in validated_sources:
        destination = stage.joinpath(*PurePosixPath(relative).parts)
        destination.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source, destination)
        os.chmod(destination, 0o644)

    executable_name = "nodecaliper.exe" if os.name == "nt" else "nodecaliper"
    executable_destination = stage / executable_name
    shutil.copyfile(binary, executable_destination)
    os.chmod(executable_destination, 0o755)


def write_manifest(stage: Path) -> None:
    entries: list[str] = []
    paths = sorted(
        stage.rglob("*"), key=lambda item: item.relative_to(stage).as_posix().encode("utf-8")
    )
    for path in paths:
        if not path.is_file():
            continue
        relative = path.relative_to(stage).as_posix()
        if relative == "SHA256SUMS":
            continue
        entries.append(f"{sha256_file(path)}  {relative}\n")
    if not entries or len(entries) + 1 > MAX_FILES:
        raise PackageError("Package file count is empty or exceeds the configured bound.")
    with (stage / "SHA256SUMS").open("w", encoding="utf-8", newline="\n") as manifest:
        manifest.write("".join(entries))


def package_files(stage: Path) -> list[tuple[str, Path, int]]:
    result: list[tuple[str, Path, int]] = []
    total_bytes = 0
    paths = sorted(
        stage.rglob("*"), key=lambda item: item.relative_to(stage).as_posix().encode("utf-8")
    )
    for path in paths:
        if not path.is_file():
            continue
        if is_reparse_or_link(path):
            raise PackageError("Package staging contains a link or reparse point.")
        relative = path.relative_to(stage).as_posix()
        safe_relative_path(relative)
        size = path.stat().st_size
        if size > MAX_FILE_BYTES:
            raise PackageError("A package file exceeds the configured size bound.")
        total_bytes += size
        if total_bytes > MAX_TOTAL_BYTES or len(result) >= MAX_FILES:
            raise PackageError("Package exceeds the configured file or total-size bound.")
        mode = 0o755 if relative in ("nodecaliper", "nodecaliper.exe") else 0o644
        result.append((relative, path, mode))
    return result


def write_zip(archive_path: Path, root_name: str, files: list[tuple[str, Path, int]]) -> None:
    with zipfile.ZipFile(archive_path, mode="x", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
        for relative, source_path, mode in files:
            info = zipfile.ZipInfo(f"{root_name}/{relative}", date_time=(1980, 1, 1, 0, 0, 0))
            info.create_system = 3
            info.compress_type = zipfile.ZIP_DEFLATED
            info.external_attr = (stat.S_IFREG | mode) << 16
            with source_path.open("rb") as source, archive.open(info, "w") as destination:
                shutil.copyfileobj(source, destination, length=64 * 1024)


def write_tar_gz(archive_path: Path, root_name: str, files: list[tuple[str, Path, int]]) -> None:
    with archive_path.open("xb") as raw_archive:
        with gzip.GzipFile(
            filename="", fileobj=raw_archive, mode="wb", compresslevel=9, mtime=0
        ) as compressed:
            with tarfile.open(fileobj=compressed, mode="w", format=tarfile.PAX_FORMAT) as archive:
                for relative, source_path, mode in files:
                    info = tarfile.TarInfo(f"{root_name}/{relative}")
                    info.size = source_path.stat().st_size
                    info.mtime = 0
                    info.uid = 0
                    info.gid = 0
                    info.uname = ""
                    info.gname = ""
                    info.mode = mode
                    with source_path.open("rb") as source:
                        archive.addfile(info, source)


def extract_zip(archive_path: Path, destination: Path, root_name: str, expected: set[str]) -> None:
    total = [0]
    seen: set[str] = set()
    with zipfile.ZipFile(archive_path, "r") as archive:
        members = archive.infolist()
        if not members or len(members) > MAX_FILES:
            raise PackageError("ZIP package has an invalid or excessive member count.")
        for member in members:
            if member.is_dir():
                raise PackageError("ZIP package contains an unexpected directory entry.")
            mode = (member.external_attr >> 16) & 0xFFFF
            if stat.S_IFMT(mode) not in (0, stat.S_IFREG):
                raise PackageError("ZIP package contains a link or unsupported file type.")
            path = safe_relative_path(member.filename)
            if len(path.parts) < 2 or path.parts[0] != root_name or member.filename not in expected:
                raise PackageError("ZIP package contains an unexpected member path.")
            if member.filename in seen:
                raise PackageError("ZIP package contains a duplicate path.")
            seen.add(member.filename)
            target = destination.joinpath(*path.parts)
            target.parent.mkdir(parents=True, exist_ok=True)
            with archive.open(member, "r") as source:
                copy_bounded(source, target, member.file_size, total)
            permissions = mode & 0o777
            if permissions:
                os.chmod(target, permissions)
    if seen != expected:
        raise PackageError("ZIP package contents do not match the staged package.")


def extract_tar_gz(archive_path: Path, destination: Path, root_name: str, expected: set[str]) -> None:
    total = [0]
    seen: set[str] = set()
    with tarfile.open(archive_path, mode="r:gz") as archive:
        members = archive.getmembers()
        if not members or len(members) > MAX_FILES:
            raise PackageError("TAR package has an invalid or excessive member count.")
        for member in members:
            if not member.isfile():
                raise PackageError("TAR package contains an unsupported member type.")
            path = safe_relative_path(member.name)
            if len(path.parts) < 2 or path.parts[0] != root_name or member.name not in expected:
                raise PackageError("TAR package contains an unexpected member path.")
            if member.name in seen:
                raise PackageError("TAR package contains a duplicate path.")
            seen.add(member.name)
            target = destination.joinpath(*path.parts)
            target.parent.mkdir(parents=True, exist_ok=True)
            source = archive.extractfile(member)
            if source is None:
                raise PackageError("TAR package contains an unreadable member.")
            with source:
                copy_bounded(source, target, member.size, total)
            os.chmod(target, member.mode & 0o777)
    if seen != expected:
        raise PackageError("TAR package contents do not match the staged package.")


def verify_manifest(package_root: Path, expected_relative: set[str]) -> None:
    manifest_path = package_root / "SHA256SUMS"
    try:
        lines = manifest_path.read_text(encoding="utf-8").splitlines()
    except (OSError, UnicodeError) as exc:
        raise PackageError("Extracted package manifest is unreadable.") from exc
    declared: dict[str, str] = {}
    for line in lines:
        match = re.fullmatch(r"([0-9a-f]{64})  (.+)", line)
        if not match:
            raise PackageError("Extracted package manifest has an invalid record.")
        relative = match.group(2)
        safe_relative_path(relative)
        if relative == "SHA256SUMS" or relative in declared:
            raise PackageError("Extracted package manifest has a duplicate or recursive entry.")
        declared[relative] = match.group(1)
    if set(declared) != expected_relative - {"SHA256SUMS"}:
        raise PackageError("Extracted package manifest does not match its contents.")
    for relative, digest in declared.items():
        path = package_root.joinpath(*PurePosixPath(relative).parts)
        if not path.is_file() or is_reparse_or_link(path) or sha256_file(path) != digest:
            raise PackageError("Extracted package file does not match its manifest digest.")


def run_smokes(executable: Path, package_root: Path, version: str) -> None:
    version_output = run_checked([str(executable), "--version"], "Packaged version smoke", package_root)
    if version_output.strip() != f"nodecaliper {version}":
        raise PackageError("Extracted executable reported an unexpected version.")

    inspect_text = run_checked(
        [str(executable), "inspect", "--json"], "Packaged inspect smoke", package_root
    )
    evaluate_text = run_checked(
        [str(executable), "evaluate", "--model-bytes", "1048576", "--json"],
        "Packaged estimate smoke",
        package_root,
    )
    try:
        inspect = json.loads(inspect_text)
        evaluate = json.loads(evaluate_text)
        gpu = inspect.get("gpu_inventory")
        claims = inspect.get("claims", {})
        if (
            inspect.get("schema_version") != 1
            or inspect.get("kind") != "hardware_snapshot"
            or not isinstance(gpu, dict)
            or gpu.get("status") not in {"complete", "partial", "unavailable"}
            or not isinstance(gpu.get("adapters"), list)
            or len(gpu["adapters"]) > 16
            or claims.get("model_gpu_fit_verified") is not False
            or claims.get("runtime_gpu_allocation_measured") is not False
            or evaluate.get("kind") != "memory_budget_estimate"
            or evaluate.get("inference_verified") is not False
        ):
            raise PackageError("Extracted executable JSON smoke did not meet the bounded schema.")
    except (json.JSONDecodeError, AttributeError, TypeError) as exc:
        raise PackageError("Extracted executable returned invalid smoke JSON.") from exc

    invalid_model = package_root / ".nodecaliper-invalid-header.gguf"
    invalid_model.write_bytes(b"NOTG" + bytes(20))
    try:
        try:
            result = subprocess.run(
                [str(executable), "model-header", "--file", str(invalid_model), "--json"],
                cwd=str(package_root),
                stdin=subprocess.DEVNULL,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                text=True,
                encoding="utf-8",
                errors="replace",
                timeout=10,
                check=False,
                shell=False,
            )
        except (OSError, subprocess.TimeoutExpired) as exc:
            raise PackageError("Packaged negative-control launch exceeded its bound.") from exc
        diagnostic_match = "unsupported model header" in (result.stdout + result.stderr).lower()
        if result.returncode != 2 or not diagnostic_match:
            raise PackageError(
                "Packaged invalid-header control mismatch "
                f"(exit={result.returncode}, expected=2, diagnostic_match={diagnostic_match})."
            )
    finally:
        invalid_model.unlink(missing_ok=True)


def main() -> int:
    if sys.version_info < MIN_PYTHON:
        raise PackageError("Python 3.8 or newer is required for native package validation.")
    repo = Path(__file__).resolve().parent.parent
    target_value = os.environ.get("CARGO_TARGET_DIR")
    if not target_value:
        raise PackageError("CARGO_TARGET_DIR must be set by the repository check script.")
    target_base_path = repo / "target"
    if not target_base_path.is_dir() or is_reparse_or_link(target_base_path):
        raise PackageError("Repository target path must be a regular directory.")
    target_base = target_base_path.resolve(strict=True)
    target_path = Path(target_value)
    if not target_path.is_absolute():
        target_path = repo / target_path
    if not target_path.is_dir() or is_reparse_or_link(target_path):
        raise PackageError("Cargo check target must be a regular directory.")
    target_dir = target_path.resolve(strict=True)
    if not target_dir.is_dir() or is_reparse_or_link(target_dir):
        raise PackageError("Cargo check target must be a regular directory.")
    try:
        target_dir.relative_to(target_base)
    except ValueError as exc:
        raise PackageError("Cargo check target must remain below the repository target directory.") from exc

    if os.name == "nt":
        expected_target = "x86_64-pc-windows-msvc"
        executable_name = "nodecaliper.exe"
        archive_suffix = ".zip"
    elif platform.system() == "Linux":
        expected_target = "x86_64-unknown-linux-gnu"
        executable_name = "nodecaliper"
        archive_suffix = ".tar.gz"
    else:
        raise PackageError("Native packages are currently supported only on Windows x64 and Linux x86_64.")

    rustc_details = run_checked(["rustc", "-vV"], "Rust target identification", repo)
    host_lines = [line[6:] for line in rustc_details.splitlines() if line.startswith("host: ")]
    if host_lines != [expected_target]:
        raise PackageError("Rust host does not match the supported native package target.")
    rustc_version = run_checked(["rustc", "--version"], "Rust version identification", repo).strip()
    cargo_version = run_checked(["cargo", "--version"], "Cargo version identification", repo).strip()

    revision = run_checked(["git", "rev-parse", "--verify", "HEAD"], "Git revision identification", repo).strip()
    if not re.fullmatch(r"[0-9a-f]{40}", revision):
        raise PackageError("Git did not provide a full commit revision.")
    if run_checked(
        ["git", "status", "--porcelain=v1", "--untracked-files=all"],
        "Clean checkout verification",
        repo,
    ).strip():
        raise PackageError("Native package validation requires a clean checkout.")

    binary = resolve_release_executable(target_dir, executable_name)
    verify_executable_paths(binary)

    version_text = run_checked([str(binary), "--version"], "Release executable version smoke", repo).strip()
    match = re.fullmatch(r"nodecaliper ([0-9]+\.[0-9]+\.[0-9]+(?:[-+][0-9A-Za-z.-]+)?)", version_text)
    if match is None:
        raise PackageError("Release executable returned an unsupported version string.")
    version = match.group(1)
    root_name = f"nodecaliper-{version}-{expected_target}"
    licenses = tracked_license_files(repo)

    artifact_root = target_dir / "native-packages"
    if artifact_root.exists() and (not artifact_root.is_dir() or is_reparse_or_link(artifact_root)):
        raise PackageError("Native package output path must be a regular directory.")
    artifact_root.mkdir(exist_ok=True)
    run_directory = Path(tempfile.mkdtemp(prefix="run-", dir=str(artifact_root)))
    archive_path = run_directory / f"{root_name}{archive_suffix}"
    with tempfile.TemporaryDirectory(prefix="nodecaliper-stage-", dir=str(target_dir)) as stage_value:
        stage = Path(stage_value)
        copy_package_files(repo, stage, binary, licenses)
        build_info = (
            f"NodeCaliper version: {version}\n"
            f"Target: {expected_target}\n"
            f"Source revision: {revision}\n"
            f"Rust: {rustc_version}\n"
            f"Cargo: {cargo_version}\n"
            f"Python package builder: {platform.python_version()}\n"
            "Runtime and model: not bundled\n"
        )
        with (stage / "BUILD-INFO.txt").open("w", encoding="utf-8", newline="\n") as info:
            info.write(build_info)
        write_manifest(stage)
        files = package_files(stage)
        if len(files) != len(set(relative for relative, _, _ in files)):
            raise PackageError("Package staging contains duplicate archive paths.")
        if archive_suffix == ".zip":
            write_zip(archive_path, root_name, files)
        else:
            write_tar_gz(archive_path, root_name, files)

        if not archive_path.is_file() or archive_path.stat().st_size <= 0:
            raise PackageError("Native package archive was not created.")
        if archive_path.stat().st_size > MAX_ARCHIVE_BYTES:
            raise PackageError("Native package archive exceeds its configured bound.")
        expected_entries = {f"{root_name}/{relative}" for relative, _, _ in files}
        with tempfile.TemporaryDirectory(prefix="nodecaliper-extract-", dir=str(target_dir)) as extract_value:
            extraction = Path(extract_value)
            if archive_suffix == ".zip":
                extract_zip(archive_path, extraction, root_name, expected_entries)
            else:
                extract_tar_gz(archive_path, extraction, root_name, expected_entries)
            extracted_root = extraction / root_name
            expected_relative = {relative for relative, _, _ in files}
            verify_manifest(extracted_root, expected_relative)
            run_smokes(extracted_root / executable_name, extracted_root, version)

    digest = sha256_file(archive_path)
    sidecar = archive_path.with_name(archive_path.name + ".sha256")
    with sidecar.open("x", encoding="ascii", newline="\n") as output:
        output.write(f"{digest}  {archive_path.name}\n")
    relative_archive = archive_path.relative_to(repo).as_posix()
    print(
        f"Native package smoke passed: {relative_archive}; {len(files)} files; "
        f"{len(licenses)} third-party license files; SHA-256 {digest}."
    )
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except PackageError as exc:
        print(f"Native package validation failed: {exc}", file=sys.stderr)
        raise SystemExit(1)
