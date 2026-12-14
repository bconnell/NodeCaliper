#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Private local browser GUI for the existing NodeCaliper executable.

Only explicit, read-only hardware assessment and GGUF inspection commands run.
No telemetry, inference, external network listener or account is involved.
"""
from __future__ import annotations

import argparse
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import secrets
import stat
import subprocess
import sys
import threading
import webbrowser

ROOT = Path(__file__).resolve().parent.parent
ASSETS = ROOT / "gui"
MAX_BODY_BYTES = 8192
MAX_OUTPUT_BYTES = 2 * 1024 * 1024
MAX_ITERATIONS = 5_000_000
MAX_UINT64 = (1 << 64) - 1
MAX_MIB = 1_048_576


def _regular_binary(path: Path) -> bool:
    try:
        info = path.lstat()
    except OSError:
        return False
    reparse_flag = getattr(stat, "FILE_ATTRIBUTE_REPARSE_POINT", 0x400)
    if stat.S_ISLNK(info.st_mode) or (getattr(info, "st_file_attributes", 0) & reparse_flag):
        return False
    return stat.S_ISREG(info.st_mode) and (os.name == "nt" or os.access(path, os.X_OK))


def resolve_binary(explicit: str | None) -> Path:
    if explicit:
        candidate = Path(explicit).expanduser().absolute()
        if not _regular_binary(candidate):
            raise ValueError("The selected NodeCaliper executable is missing or unsafe")
        return candidate
    suffix = ".exe" if os.name == "nt" else ""
    for candidate in (
        ROOT / ("nodecaliper" + suffix),
        ROOT / "target" / "check" / "release" / ("nodecaliper" + suffix),
        ROOT / "target" / "release" / ("nodecaliper" + suffix),
    ):
        if _regular_binary(candidate):
            return candidate
    raise ValueError("No built NodeCaliper executable found. Run the documented resource preflight before building")


def _integer(value: object, minimum: int, maximum: int) -> int:
    if isinstance(value, bool) or not isinstance(value, int) or not minimum <= value <= maximum:
        raise ValueError("Value must be a whole number within the supported range")
    return value


def command_arguments(action: str, data: object) -> list[str]:
    if not isinstance(data, dict):
        raise ValueError("Invalid request")
    if action == "inspect":
        if data:
            raise ValueError("Hardware inspection does not accept parameters")
        return ["inspect", "--json"]
    if action == "evaluate":
        if set(data) != {"model_bytes", "overhead_mib", "reserve_mib"}:
            raise ValueError("Unexpected memory estimate parameters")
        size = _integer(data["model_bytes"], 1, MAX_UINT64)
        overhead = _integer(data["overhead_mib"], 0, MAX_MIB)
        reserve = _integer(data["reserve_mib"], 0, MAX_MIB)
        return ["evaluate", "--model-bytes", str(size), "--overhead-mib", str(overhead),
                "--reserve-mib", str(reserve), "--json"]
    if action == "cpu-probe":
        if set(data) != {"iterations"}:
            raise ValueError("Unexpected CPU probe parameters")
        return ["cpu-probe", "--iterations", str(_integer(data["iterations"], 1, MAX_ITERATIONS)), "--json"]
    if action in ("model-header", "model-summary", "model-validate"):
        if set(data) != {"path"}:
            raise ValueError("One explicit local model path is required")
        model_path = data["path"]
        if (not isinstance(model_path, str) or not 1 <= len(model_path) <= 1024
                or any(ord(char) < 32 or ord(char) == 127 for char in model_path)
                or not Path(model_path).is_absolute()):
            raise ValueError("Enter an absolute local model file path")
        return [action, "--file", model_path, "--json"]
    raise ValueError("Unsupported action")


def run_command(binary: Path, action: str, data: object) -> dict:
    args = command_arguments(action, data)
    flags = subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0
    try:
        result = subprocess.run([str(binary)] + args, stdin=subprocess.DEVNULL,
                                stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                timeout={"cpu-probe": 20, "model-summary": 30,
                                         "model-validate": 60}.get(action, 12),
                                creationflags=flags, check=False)
    except subprocess.TimeoutExpired as exc:
        raise RuntimeError("The local command exceeded its bounded execution time") from exc
    except OSError as exc:
        raise RuntimeError("Could not start the selected executable") from exc
    if result.returncode != 0:
        raise RuntimeError("NodeCaliper rejected the request (exit {})".format(result.returncode))
    if len(result.stdout) > MAX_OUTPUT_BYTES:
        raise RuntimeError("NodeCaliper output exceeds the GUI transfer safety limit")
    try:
        value = json.loads(result.stdout)
    except (ValueError, UnicodeDecodeError) as exc:
        raise RuntimeError("NodeCaliper did not return valid JSON") from exc
    expected = {"inspect": "hardware_snapshot", "evaluate": "memory_budget_estimate",
                "cpu-probe": "cpu_integer_probe", "model-header": "model_header",
                "model-summary": "model_metadata_summary",
                "model-validate": "gguf_structure_validation"}[action]
    if not isinstance(value, dict) or value.get("schema_version") != 1 or value.get("kind") != expected:
        raise RuntimeError("NodeCaliper returned an unexpected report schema")
    return value


class LocalServer(ThreadingHTTPServer):
    allow_reuse_address = False
    daemon_threads = True

    def __init__(self, binary: Path):
        self.binary = binary
        self.token = secrets.token_urlsafe(32)
        self.execution_lock = threading.Lock()
        super().__init__(("127.0.0.1", 0), RequestHandler)
        self.origin = "http://127.0.0.1:{}".format(self.server_port)


class RequestHandler(BaseHTTPRequestHandler):
    # Always close response connections. A browser may otherwise hold an idle
    # HTTP/1.1 socket and starve a single-owner request loop.
    protocol_version = "HTTP/1.0"

    def log_message(self, *args: object) -> None:
        pass

    def _headers(self, status: int, type_name: str, length: int) -> None:
        self.send_response(status)
        self.send_header("Content-Type", type_name)
        self.send_header("Content-Length", str(length))
        self.send_header("Connection", "close")
        self.send_header("Cache-Control", "no-store")
        self.send_header("X-Content-Type-Options", "nosniff")
        self.send_header("X-Frame-Options", "DENY")
        self.send_header("Referrer-Policy", "no-referrer")
        self.send_header("Cross-Origin-Resource-Policy", "same-origin")
        self.send_header("Cross-Origin-Opener-Policy", "same-origin")
        self.send_header("Content-Security-Policy", "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'")
        self.end_headers()

    def _send(self, status: int, payload: bytes, content_type: str) -> None:
        self._headers(status, content_type, len(payload))
        self.wfile.write(payload)

    def _json(self, status: int, value: object) -> None:
        self._send(status, json.dumps(value, separators=(",", ":")).encode("utf-8"),
                   "application/json; charset=utf-8")

    def _host_valid(self) -> bool:
        return self.headers.get("Host") == "127.0.0.1:{}".format(self.server.server_port)

    def do_GET(self) -> None:
        if not self._host_valid():
            self._json(403, {"error": "Incorrect local host"})
            return
        resources = {
            "/": ("index.html", "text/html; charset=utf-8"),
            "/app.css": ("app.css", "text/css; charset=utf-8"),
            "/app.js": ("app.js", "text/javascript; charset=utf-8"),
        }
        path = self.path.split("?", 1)[0]
        if path == "/favicon.ico":
            self._send(204, b"", "text/plain")
            return
        if path not in resources:
            self._json(404, {"error": "Not found"})
            return
        filename, mime = resources[path]
        try:
            content = (ASSETS / filename).read_bytes()
        except OSError:
            self._json(500, {"error": "GUI asset unavailable"})
            return
        if path == "/":
            content = content.replace(b"__LOCAL_TOKEN__", self.server.token.encode("ascii"))
        self._send(200, content, mime)

    def do_POST(self) -> None:
        if not self._host_valid() or self.headers.get("Origin") != self.server.origin:
            self._json(403, {"error": "Request not from the local GUI"})
            return
        if self.headers.get("X-NodeCaliper-Token") != self.server.token:
            self._json(403, {"error": "Invalid session token"})
            return
        if self.headers.get("Content-Type", "").split(";", 1)[0].strip() != "application/json":
            self._json(415, {"error": "Expected application/json"})
            return
        if self.headers.get("Transfer-Encoding"):
            self._json(400, {"error": "Streaming requests are not supported"})
            return
        length = self.headers.get("Content-Length")
        if length is None or len(length) > 8 or not length.isascii() or not length.isdigit():
            self._json(411, {"error": "Request length required"})
            return
        body_length = int(length)
        if body_length > MAX_BODY_BYTES or body_length == 0:
            self._json(413, {"error": "Request too large or empty"})
            return
        action = {"/api/inspect": "inspect", "/api/evaluate": "evaluate",
                  "/api/cpu-probe": "cpu-probe", "/api/model-header": "model-header",
                  "/api/model-summary": "model-summary",
                  "/api/model-validate": "model-validate"}.get(self.path)
        if action is None:
            self._json(404, {"error": "Unsupported action"})
            return
        try:
            data = json.loads(self.rfile.read(body_length))
            # Validate all arguments before acquiring the one-child execution slot.
            command_arguments(action, data)
        except (ValueError, UnicodeDecodeError) as exc:
            self._json(400, {"error": str(exc)[:160]})
            return
        if not self.server.execution_lock.acquire(blocking=False):
            self._json(429, {"error": "Another local measurement is in progress. Try again."})
            return
        try:
            result = run_command(self.server.binary, action, data)
        except RuntimeError as exc:
            self._json(502, {"error": str(exc)[:160]})
            return
        finally:
            self.server.execution_lock.release()
        self._json(200, result)


def main() -> int:
    parser = argparse.ArgumentParser(description="Launch NodeCaliper's private local browser GUI")
    parser.add_argument("--executable", help="Explicit path to an existing NodeCaliper binary")
    parser.add_argument("--no-browser", action="store_true", help="Run headlessly for test automation")
    args = parser.parse_args()
    try:
        binary = resolve_binary(args.executable)
        process = subprocess.run([str(binary), "--version"], capture_output=True,
                                 timeout=5, check=False)
        if process.returncode != 0 or not process.stdout.startswith(b"nodecaliper "):
            raise ValueError("The selected executable does not identify itself as NodeCaliper")
    except (ValueError, subprocess.SubprocessError, OSError) as exc:
        print("NodeCaliper GUI: {}".format(exc), file=sys.stderr)
        return 2
    server = LocalServer(binary)
    address = server.origin + "/"
    print("NodeCaliper GUI running at {} (Ctrl+C to stop)".format(address), flush=True)
    if not args.no_browser:
        webbrowser.open(address, new=1)
    try:
        server.serve_forever(poll_interval=0.2)
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()
    return 0


if __name__ == "__main__":
    sys.exit(main())
