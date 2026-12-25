#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Private local browser GUI for the existing NodeCaliper executable.

Only explicit, read-only hardware assessment and GGUF inspection commands run.
No telemetry, inference, external network listener or account is involved.
"""
from __future__ import annotations

import argparse
import hashlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import secrets
import socket
import time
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
REQUEST_READ_DEADLINE_SECONDS = 10.0
SOCKET_IDLE_TIMEOUT_SECONDS = 5.0
# A local browser needs concurrent assets while one measurement runs.
# Bound request workers by hardware within a small, deliberate safety budget.
MAX_CONNECTIONS = max(4, min(16, 2 * (os.cpu_count() or 1)))


class ChildCleanupUncertain(RuntimeError):
    """The selected executable kept resources open; do not launch another."""


def _local_absolute_path(path: Path) -> bool:
    if not path.is_absolute():
        return False
    if os.name == "nt":
        # Reject UNC and device namespaces before any filesystem operation.
        return len(path.drive) == 2 and path.drive[0].isascii() and path.drive[0].isalpha() and path.drive[1] == ":"
    return True


def _reject_duplicate_pairs(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError("Duplicate JSON key")
        result[key] = value
    return result


def _reject_nonfinite(value):
    raise ValueError("Non-finite JSON number")


def _strict_json(raw):
    return json.loads(raw, object_pairs_hook=_reject_duplicate_pairs,
                      parse_constant=_reject_nonfinite)


def _run_bounded(argv, timeout, *, limit=MAX_OUTPUT_BYTES):
    """Capture only the bounded output of a single explicitly selected child.

    Readers stop retaining data immediately at their limits. The parent
    terminates only the directly owned child on timeout/overflow. If pipes
    remain open after that child exits, fail closed rather than launching more.
    """
    flags = subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0
    child = subprocess.Popen(argv, stdin=subprocess.DEVNULL,
                             stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                             creationflags=flags)
    overflow = threading.Event()
    reader_error = threading.Event()
    captured = [bytearray(), bytearray()]

    def collect(pipe, slot):
        try:
            while True:
                chunk = os.read(pipe.fileno(), 8192)
                if not chunk:
                    return
                remaining = limit - len(captured[slot])
                if len(chunk) > remaining:
                    captured[slot].extend(chunk[:remaining])
                    overflow.set()
                    return
                captured[slot].extend(chunk)
        except OSError:
            reader_error.set()
        finally:
            pipe.close()

    readers = [threading.Thread(target=collect, args=(pipe, slot), daemon=True)
               for slot, pipe in enumerate((child.stdout, child.stderr))]
    started_readers = []
    deadline = time.monotonic() + timeout
    reason = None
    try:
        for reader in readers:
            reader.start()
            started_readers.append(reader)
        while child.poll() is None:
            if overflow.is_set():
                reason = "NodeCaliper output exceeds the GUI transfer safety limit"
                break
            if reader_error.is_set():
                reason = "NodeCaliper output could not be read"
                break
            if time.monotonic() >= deadline:
                reason = "The local command exceeded its bounded execution time"
                break
            time.sleep(0.01)
    finally:
        if child.poll() is None:
            try:
                child.kill()
            except ProcessLookupError:
                pass
            try:
                child.wait(timeout=2)
            except subprocess.TimeoutExpired as exc:
                raise ChildCleanupUncertain("The owned child did not terminate within the cleanup window") from exc
        for slot, reader in enumerate(readers):
            if reader not in started_readers:
                (child.stdout, child.stderr)[slot].close()
        drain_deadline = time.monotonic() + 2
        for reader in started_readers:
            reader.join(max(0, drain_deadline - time.monotonic()))
        if any(reader.is_alive() for reader in started_readers):
            raise ChildCleanupUncertain("The owned child's pipes did not close; restart after checking the selected executable")
    if overflow.is_set():
        raise RuntimeError("NodeCaliper output exceeds the GUI transfer safety limit")
    if reader_error.is_set():
        raise RuntimeError("NodeCaliper output could not be read")
    if reason:
        raise RuntimeError(reason)
    return subprocess.CompletedProcess(argv, child.returncode, bytes(captured[0]), bytes(captured[1]))


def _regular_binary(path: Path) -> bool:
    try:
        info = path.lstat()
    except OSError:
        return False
    reparse_flag = getattr(stat, "FILE_ATTRIBUTE_REPARSE_POINT", 0x400)
    if stat.S_ISLNK(info.st_mode) or (getattr(info, "st_file_attributes", 0) & reparse_flag):
        return False
    return stat.S_ISREG(info.st_mode) and (os.name == "nt" or os.access(path, os.X_OK))


def binary_fingerprint(path: Path):
    """Bind a GUI session to the selected executable's observed bytes."""
    if not _local_absolute_path(path) or not _regular_binary(path):
        raise RuntimeError("The selected executable is missing or unsafe")
    deadline = time.monotonic() + 5
    digest = hashlib.sha256()
    def identity(info):
        return (info.st_dev, info.st_ino, info.st_size, info.st_mtime_ns)
    try:
        before = path.lstat()
        with path.open("rb") as stream:
            if identity(os.fstat(stream.fileno())) != identity(before):
                raise RuntimeError("Selected executable changed during identity check")
            for chunk in iter(lambda: stream.read(65536), b""):
                if time.monotonic() >= deadline:
                    raise RuntimeError("Executable identity check exceeded its time limit")
                digest.update(chunk)
            if identity(os.fstat(stream.fileno())) != identity(before):
                raise RuntimeError("Selected executable changed during identity check")
        if not _regular_binary(path) or identity(path.lstat()) != identity(before):
            raise RuntimeError("Selected executable changed during identity check")
    except OSError as exc:
        raise RuntimeError("Selected executable identity could not be read") from exc
    return identity(before), digest.hexdigest()


def resolve_binary(explicit: str | None) -> Path:
    if explicit:
        candidate = Path(explicit).expanduser().absolute()
        if not _local_absolute_path(candidate) or not _regular_binary(candidate):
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
                or not _local_absolute_path(Path(model_path))):
            raise ValueError("Enter an absolute local model file path")
        return [action, "--file", model_path, "--json"]
    raise ValueError("Unsupported action")


def run_command(binary: Path, action: str, data: object) -> dict:
    args = command_arguments(action, data)
    if not _regular_binary(binary):
        raise RuntimeError("The selected NodeCaliper executable is missing or unsafe")
    try:
        result = _run_bounded([str(binary)] + args,
                              {"cpu-probe": 20, "model-summary": 30,
                               "model-validate": 60}.get(action, 12))
    except OSError as exc:
        raise RuntimeError("Could not start the selected executable") from exc
    if result.returncode != 0:
        raise RuntimeError("NodeCaliper rejected the request (exit {})".format(result.returncode))
    if len(result.stdout) > MAX_OUTPUT_BYTES:
        raise RuntimeError("NodeCaliper output exceeds the GUI transfer safety limit")
    try:
        value = _strict_json(result.stdout)
    except (ValueError, UnicodeDecodeError, RecursionError) as exc:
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
    daemon_threads = False
    block_on_close = True

    def __init__(self, binary: Path, *, max_connections=MAX_CONNECTIONS,
                 read_deadline=REQUEST_READ_DEADLINE_SECONDS, expected_binary_identity=None):
        self.binary = binary
        self.expected_binary_identity = expected_binary_identity
        self.token = secrets.token_urlsafe(32)
        self.execution_lock = threading.Lock()
        self.execution_disabled = False
        self._connection_lock = threading.Lock()
        self._connections = set()
        self._reading = {}
        self._max_connections = max_connections
        self._read_deadline = read_deadline
        super().__init__(("127.0.0.1", 0), RequestHandler)
        self.origin = "http://127.0.0.1:{}".format(self.server_port)

    @property
    def active_connections(self):
        with self._connection_lock:
            return len(self._connections)

    def process_request(self, request, client_address):
        with self._connection_lock:
            admitted = len(self._connections) < self._max_connections
            if admitted:
                self._connections.add(request)
                self._reading[request] = time.monotonic() + self._read_deadline
        if not admitted:
            self.shutdown_request(request)
            return
        try:
            request.settimeout(min(SOCKET_IDLE_TIMEOUT_SECONDS, self._read_deadline))
            super().process_request(request, client_address)
        except BaseException:
            self._release(request)
            self.shutdown_request(request)
            raise

    def _release(self, request):
        with self._connection_lock:
            self._reading.pop(request, None)
            self._connections.discard(request)

    def process_request_thread(self, request, client_address):
        try:
            super().process_request_thread(request, client_address)
        finally:
            self._release(request)

    def request_read_complete(self, request):
        with self._connection_lock:
            self._reading.pop(request, None)

    def _expire_readers(self, *, all_readers=False):
        now = time.monotonic()
        with self._connection_lock:
            for request, deadline in tuple(self._reading.items()):
                if all_readers or now >= deadline:
                    self._reading.pop(request, None)
                    try:
                        request.shutdown(socket.SHUT_RDWR)
                    except OSError:
                        pass

    def service_actions(self):
        self._expire_readers()

    def handle_error(self, request, client_address):
        if not isinstance(sys.exc_info()[1], (ConnectionError, TimeoutError, OSError)):
            print("NodeCaliper GUI: local request failed", file=sys.stderr)

    def server_close(self):
        self._expire_readers(all_readers=True)
        super().server_close()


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
        return self.headers.get_all("Host") == ["127.0.0.1:{}".format(self.server.server_port)]

    def do_GET(self) -> None:
        self.server.request_read_complete(self.connection)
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

    def _deny_post(self, message: str) -> None:
        # Drain only a small, unambiguous declared body before rejecting.
        # Closing a socket with unread incoming data may discard a response on
        # Windows. Never interpret the rejected body or extend its read budget.
        lengths = self.headers.get_all("Content-Length", [])
        if (not self.headers.get_all("Transfer-Encoding") and len(lengths) == 1
                and len(lengths[0]) <= 8 and lengths[0].isascii() and lengths[0].isdigit()
                and int(lengths[0]) <= MAX_BODY_BYTES):
            try:
                self.rfile.read(int(lengths[0]))
            except OSError:
                return
        self.server.request_read_complete(self.connection)
        self._json(403, {"error": message})

    def do_POST(self) -> None:
        if not self._host_valid() or self.headers.get_all("Origin") != [self.server.origin]:
            self._deny_post("Request not from the local GUI")
            return
        if self.headers.get_all("X-NodeCaliper-Token") != [self.server.token]:
            self._deny_post("Invalid session token")
            return
        if len(self.headers.get_all("Content-Type", [])) != 1 or self.headers.get("Content-Type", "").split(";", 1)[0].strip() != "application/json":
            self._json(415, {"error": "Expected application/json"})
            return
        if self.headers.get_all("Transfer-Encoding"):
            self._json(400, {"error": "Streaming requests are not supported"})
            return
        lengths = self.headers.get_all("Content-Length", [])
        if len(lengths) > 1:
            self._json(400, {"error": "Ambiguous request length"})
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
            raw_body = self.rfile.read(body_length)
            if len(raw_body) != body_length:
                raise ValueError("Incomplete request")
            self.server.request_read_complete(self.connection)
            data = _strict_json(raw_body)
            # Validate all arguments before acquiring the one-child execution slot.
            command_arguments(action, data)
        except (ValueError, UnicodeDecodeError, RecursionError, OSError) as exc:
            self._json(400, {"error": str(exc)[:160]})
            return
        if not self.server.execution_lock.acquire(blocking=False):
            self._json(429, {"error": "Another local measurement is in progress. Try again."})
            return
        try:
            if self.server.execution_disabled:
                self._json(503, {"error": "Execution disabled after uncertain child cleanup"})
                return
            if self.server.expected_binary_identity is not None:
                if binary_fingerprint(self.server.binary) != self.server.expected_binary_identity:
                    self.server.execution_disabled = True
                    self._json(503, {"error": "Selected executable changed. Restart the GUI after verifying it."})
                    return
            result = run_command(self.server.binary, action, data)
        except ChildCleanupUncertain as exc:
            self.server.execution_disabled = True
            self._json(503, {"error": str(exc)[:160]})
            return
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
        expected_binary_identity = binary_fingerprint(binary)
        process = _run_bounded([str(binary), "--version"], 5, limit=8192)
        if binary_fingerprint(binary) != expected_binary_identity:
            raise RuntimeError("Selected executable changed during startup")
        if process.returncode != 0 or not process.stdout.startswith(b"nodecaliper "):
            raise ValueError("The selected executable does not identify itself as NodeCaliper")
    except (ValueError, subprocess.SubprocessError, OSError, RuntimeError) as exc:
        print("NodeCaliper GUI: {}".format(exc), file=sys.stderr)
        return 2
    server = LocalServer(binary, expected_binary_identity=expected_binary_identity)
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
