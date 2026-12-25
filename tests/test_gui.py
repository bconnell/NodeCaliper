# SPDX-License-Identifier: MPL-2.0
"""Tests for the private local GUI, including real CLI smoke on native gates."""
from __future__ import annotations
import importlib.util
import json
import os
import socket
import struct
import tempfile
from pathlib import Path
import subprocess
import threading
import time
import sys
import unittest
from unittest.mock import patch
from urllib.error import HTTPError
from urllib.request import Request, urlopen

ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location("nodecaliper_gui", ROOT / "scripts" / "gui.py")
gui = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(gui)


class ValidationTests(unittest.TestCase):
    def test_allowlisted_commands(self):
        self.assertEqual(gui.command_arguments("inspect", {}), ["inspect", "--json"])
        self.assertEqual(gui.command_arguments("cpu-probe", {"iterations": 10}),
                         ["cpu-probe", "--iterations", "10", "--json"])
        self.assertEqual(gui.command_arguments("evaluate",
                         {"model_bytes": 1024, "overhead_mib": 512, "reserve_mib": 1024}),
                         ["evaluate", "--model-bytes", "1024", "--overhead-mib", "512",
                          "--reserve-mib", "1024", "--json"])
        with self.assertRaises(ValueError):
            gui.command_arguments("benchmark", {})
        model = str(ROOT / "synthetic.gguf")
        for action in ("model-header", "model-summary", "model-validate"):
            self.assertEqual(gui.command_arguments(action, {"path": model}),
                             [action, "--file", model, "--json"])

    def test_rejects_injections_invalid_numbers_and_unknown_options(self):
        for data in ({"model_bytes": 0, "overhead_mib": 0, "reserve_mib": 0},
                     {"model_bytes": True, "overhead_mib": 512, "reserve_mib": 0},
                     {"model_bytes": -1, "overhead_mib": 512, "reserve_mib": 0},
                     {"model_bytes": 1, "overhead_mib": 1048577, "reserve_mib": 0},
                     {"model_bytes": 1, "overhead_mib": 512, "reserve_mib": 0, "model_file": "../x"},
                     {"model_bytes": 1}):
            with self.assertRaises(ValueError):
                gui.command_arguments("evaluate", data)
        for data in ({"iterations": 0}, {"iterations": 5000001}, {"iterations": 1.2},
                     {"iterations": "3"}, {"iterations": False}, {"iterations": 10, "runtime": "x"}):
            with self.assertRaises(ValueError):
                gui.command_arguments("cpu-probe", data)
        for action in ("model-header", "model-summary", "model-validate"):
            for data in ({}, {"path": ""}, {"path": "./relative.gguf"},
                         {"path": 5}, {"path": True},
                         {"path": str(ROOT / "model.gguf") + "\n"},
                         {"path": str(ROOT / "model.gguf"), "exec": "run"},
                         {"path": str(ROOT / "model.gguf") * 300}):
                with self.assertRaises(ValueError):
                    gui.command_arguments(action, data)

    def test_child_errors_never_expose_paths(self):
        failed = subprocess.CompletedProcess([], 2, b"", b"C:\\private\\credentials")
        with patch.object(gui, "_regular_binary", return_value=True), patch.object(gui, "_run_bounded", return_value=failed):
            with self.assertRaises(RuntimeError) as error:
                gui.run_command(Path("unused"), "inspect", {})
            self.assertNotIn("private", str(error.exception))

    def test_schema_mismatch_is_rejected(self):
        bad = subprocess.CompletedProcess([], 0, b'{"schema_version":1,"kind":"other"}', b"")
        with patch.object(gui, "_regular_binary", return_value=True), patch.object(gui, "_run_bounded", return_value=bad):
            with self.assertRaises(RuntimeError):
                gui.run_command(Path("unused"), "inspect", {})

    def test_bounded_capture_refuses_both_streams_and_reaps_child(self):
        for stream in ("stdout", "stderr"):
            with self.subTest(stream=stream):
                with self.assertRaisesRegex(RuntimeError, "output exceeds"):
                    gui._run_bounded([sys.executable, "-c",
                                     "import sys; sys." + stream + ".buffer.write(b'x' * 32768); sys." + stream + ".flush()"],
                                     5, limit=1024)

    def test_bounded_capture_reports_timeout_without_retaining_unbounded_output(self):
        with self.assertRaisesRegex(RuntimeError, "bounded execution time"):
            gui._run_bounded([sys.executable, "-c", "import time; time.sleep(10)"], 0.2, limit=1024)

    def test_capture_preserves_small_stdout_and_exit_code(self):
        result = gui._run_bounded([sys.executable, "-c", "import sys; print('ok'); sys.exit(3)"], 5, limit=1024)
        self.assertEqual(result.stdout.strip(), b"ok")
        self.assertEqual(result.returncode, 3)


class HttpTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.server = gui.LocalServer(Path("synthetic-executable"))
        cls.thread = threading.Thread(target=cls.server.serve_forever,
                                      kwargs={"poll_interval": 0.05}, daemon=True)
        cls.thread.start()

    @classmethod
    def tearDownClass(cls):
        cls.server.shutdown()
        cls.server.server_close()
        cls.thread.join(timeout=5)

    def request(self, route, data=None, token=None, origin=None, host=None):
        host = host or "127.0.0.1:{}".format(self.server.server_port)
        headers = {"Host": host}
        if data is None:
            req = Request(self.server.origin + route, headers=headers)
        else:
            headers.update({
                "Origin": self.server.origin if origin is None else origin,
                "X-NodeCaliper-Token": self.server.token if token is None else token,
                "Content-Type": "application/json",
            })
            req = Request(self.server.origin + route,
                          data=json.dumps(data).encode("utf-8"),
                          headers=headers, method="POST")
        try:
            with urlopen(req, timeout=5) as response:
                return response.status, response.read(), response.headers
        except HTTPError as error:
            return error.code, error.read(), error.headers

    def test_serves_dashboard_and_assets_without_external_scripts(self):
        status, body, headers = self.request("/")
        self.assertEqual(status, 200)
        self.assertIn(b"NodeCaliper", body)
        self.assertIn(self.server.token.encode("ascii"), body)
        self.assertIn("default-src 'none'", headers["Content-Security-Policy"])
        self.assertEqual(headers["Cache-Control"], "no-store")
        for path in ("/app.css", "/app.js"):
            status, payload, _ = self.request(path)
            self.assertEqual(status, 200)
            self.assertGreater(len(payload), 1000)
        self.assertNotIn(b"googleapis", body)

    def test_gui_does_not_render_unmeasured_chart_bars(self):
        html = (gui.ASSETS / "index.html").read_text(encoding="utf-8")
        javascript = (gui.ASSETS / "app.js").read_text(encoding="utf-8")
        self.assertNotIn('class="vbar"', html)
        self.assertNotIn("ILLUSTRATIVE GRAPHIC", html)
        self.assertIn('id="probe-visual-value">Not measured', html)
        self.assertIn("checksum_hex", javascript)
        self.assertIn("probe-visual-value", javascript)

    def test_prevents_cross_origin_invalid_token_and_host(self):
        for kwargs in ({"token": "bad"},
                       {"origin": "https://attacker.example"},
                       {"host": "attacker.example"}):
            status, _, _ = self.request("/api/inspect", {}, **kwargs)
            self.assertEqual(status, 403)

    def test_rejects_unlisted_actions_and_oversized_data(self):
        with patch.object(gui, "run_command") as runner:
            status, _, _ = self.request("/api/benchmark", {})
            self.assertEqual(status, 404)
            status, _, _ = self.request("/api/inspect", {"padding": "X" * (gui.MAX_BODY_BYTES + 1)})
            self.assertEqual(status, 413)
            runner.assert_not_called()

    def raw_post(self, raw, extra_headers=""):
        host = "127.0.0.1:{}".format(self.server.server_port)
        headers = ("POST /api/cpu-probe HTTP/1.0\r\nHost: " + host +
                   "\r\nOrigin: " + self.server.origin + "\r\nX-NodeCaliper-Token: " + self.server.token +
                   "\r\nContent-Type: application/json\r\nContent-Length: " + str(len(raw)) +
                   "\r\n" + extra_headers + "\r\n")
        with socket.create_connection(("127.0.0.1", self.server.server_port), timeout=3) as sock:
            sock.sendall(headers.encode("ascii") + raw)
            return sock.recv(1024)

    def test_duplicate_json_and_ambiguous_length_never_execute(self):
        report = {"schema_version": 1, "kind": "cpu_integer_probe"}
        with patch.object(gui, "run_command", return_value=report) as runner:
            self.assertIn(b"400", self.raw_post(b'{"iterations":1,"iterations":2}'))
            body = b'{"iterations":1}'
            self.assertIn(b"400", self.raw_post(body, "Content-Length: {}\r\n".format(len(body))))
            runner.assert_not_called()

    def test_slow_incomplete_connections_are_bounded_and_recovered(self):
        local = gui.LocalServer(Path("synthetic"), max_connections=2, read_deadline=0.35)
        worker = threading.Thread(target=local.serve_forever, kwargs={"poll_interval": 0.02}, daemon=True)
        worker.start()
        sockets = []
        try:
            for _ in range(2):
                sock = socket.create_connection(("127.0.0.1", local.server_port), timeout=2)
                sockets.append(sock)
                sock.sendall(b"GET / HTTP/1.0\r\n")
            end = time.monotonic() + 2
            while local.active_connections < 2 and time.monotonic() < end:
                time.sleep(0.01)
            self.assertEqual(local.active_connections, 2)
            with socket.create_connection(("127.0.0.1", local.server_port), timeout=2) as extra:
                extra.settimeout(1)
                # Saturated listener closes the excess connection, never creates another worker.
                try:
                    self.assertEqual(extra.recv(1), b"")
                except ConnectionResetError:
                    pass
            end = time.monotonic() + 2
            while local.active_connections and time.monotonic() < end:
                time.sleep(0.02)
            self.assertEqual(local.active_connections, 0)
            req = Request(local.origin + "/app.js", headers={"Host": "127.0.0.1:{}".format(local.server_port)})
            with urlopen(req, timeout=2) as response:
                self.assertEqual(response.status, 200)
        finally:
            for sock in sockets:
                sock.close()
            local.shutdown()
            local.server_close()
            worker.join(timeout=3)

    def test_changed_selected_binary_never_executes(self):
        with tempfile.TemporaryDirectory(prefix="nodecaliper-binary-identity-test-") as folder:
            executable = Path(folder) / ("fixture.exe" if os.name == "nt" else "fixture")
            executable.write_bytes(b"before")
            if os.name != "nt":
                executable.chmod(0o700)
            identity = gui.binary_fingerprint(executable)
            server = gui.LocalServer(executable, expected_binary_identity=identity)
            worker = threading.Thread(target=server.serve_forever, kwargs={"poll_interval": 0.02}, daemon=True)
            worker.start()
            try:
                executable.write_bytes(b"after!")
                request = Request(server.origin + "/api/inspect", data=b"{}", method="POST",
                                  headers={"Host": "127.0.0.1:{}".format(server.server_port),
                                           "Origin": server.origin, "X-NodeCaliper-Token": server.token,
                                           "Content-Type": "application/json"})
                with patch.object(gui, "run_command") as runner:
                    with self.assertRaises(HTTPError) as caught:
                        urlopen(request, timeout=3)
                    self.assertEqual(caught.exception.code, 503)
                    self.assertTrue(server.execution_disabled)
                    runner.assert_not_called()
            finally:
                server.shutdown()
                server.server_close()
                worker.join(timeout=3)

    def test_get_cannot_run_commands(self):
        status, _, _ = self.request("/api/cpu-probe")
        self.assertEqual(status, 404)

    def test_persistent_connection_cannot_starve_next_browser_asset(self):
        # Reproduces the production failure: an idle HTTP/1.1 connection
        # previously blocked every other request to the single-thread server.
        with socket.create_connection(("127.0.0.1", self.server.server_port), timeout=3) as first:
            first.settimeout(3)
            first.sendall((
                "GET / HTTP/1.1\r\n"
                "Host: 127.0.0.1:{}\r\n"
                "Connection: keep-alive\r\n\r\n"
            ).format(self.server.server_port).encode("ascii"))
            first_reply = first.recv(512)
            self.assertIn(b"200 OK", first_reply)
            self.assertIn(b"Connection: close", first_reply)
            status, script, _ = self.request("/app.js")
            self.assertEqual(status, 200)
            self.assertIn(b"inspect", script)

    def test_long_measurement_does_not_block_other_browser_resources(self):
        started = threading.Event()
        release = threading.Event()
        pending = []
        report = {
            "schema_version": 1, "kind": "cpu_integer_probe",
            "iterations": 1, "elapsed_nanoseconds": 1000,
            "checksum": 10, "inference_benchmark": False,
        }

        def slow_command(binary, action, data):
            started.set()
            if not release.wait(3):
                raise RuntimeError("Synthetic timing fixture stalled")
            return report

        def run_post():
            try:
                pending.append(self.request("/api/cpu-probe", {"iterations": 1})[0])
            except Exception as error:
                pending.append(error)

        with patch.object(gui, "run_command", side_effect=slow_command):
            worker = threading.Thread(target=run_post, daemon=True)
            worker.start()
            try:
                self.assertTrue(started.wait(2))
                status, body, _ = self.request("/app.css")
                self.assertEqual(status, 200)
                self.assertGreater(len(body), 1000)
                # Only one owned child measurement may execute at once.
                status, _, _ = self.request("/api/inspect", {})
                self.assertEqual(status, 429)
            finally:
                release.set()
                worker.join(timeout=4)
        self.assertEqual(pending, [200])

    def test_inspect_returns_live_backend_result(self):
        report = {
            "schema_version": 1, "kind": "hardware_snapshot", "os": "windows",
            "architecture": "x86_64", "logical_processors": 8,
            "memory_total_bytes": 17179869184, "memory_available_bytes": 9437184000,
            "gpu_inventory": {"status": "complete", "source": "test", "adapters": []},
            "claims": {"model_gpu_fit_verified": False, "runtime_gpu_allocation_measured": False},
        }
        with patch.object(gui, "run_command", return_value=report) as run:
            status, payload, _ = self.request("/api/inspect", {})
        self.assertEqual(status, 200)
        self.assertEqual(json.loads(payload), report)
        run.assert_called_once_with(self.server.binary, "inspect", {})

    def test_invalid_model_input_never_starts_binary(self):
        with patch.object(gui, "_run_bounded") as runner:
            status, _, _ = self.request("/api/evaluate", {"model_bytes": -1})
            self.assertEqual(status, 400)
            status, _, _ = self.request("/api/model-validate", {"path": "../bad.gguf"})
            self.assertEqual(status, 400)
            runner.assert_not_called()

    def test_model_file_api_reaches_allowlisted_command(self):
        report = {"schema_version": 1, "kind": "model_metadata_summary",
                  "architecture": "llama", "metadata_scan_complete": True,
                  "contents_validated": False}
        model = str(ROOT / "example.gguf")
        with patch.object(gui, "run_command", return_value=report) as runner:
            status, data, _ = self.request("/api/model-summary", {"path": model})
            self.assertEqual(status, 200)
            self.assertEqual(json.loads(data), report)
            runner.assert_called_once_with(self.server.binary, "model-summary", {"path": model})


class NativeCliTests(unittest.TestCase):
    def test_real_executable_is_exercised_when_provided(self):
        binary = os.environ.get("NODECALIPER_GUI_BINARY")
        if not binary:
            self.skipTest("Native release gate supplies binary path")
        path = gui.resolve_binary(binary)
        info = gui.run_command(path, "inspect", {})
        self.assertIn(info["gpu_inventory"]["status"], ("complete", "partial", "unavailable"))
        estimate = gui.run_command(path, "evaluate",
                                   {"model_bytes": 4294967296, "overhead_mib": 512, "reserve_mib": 1024})
        self.assertIs(estimate["inference_verified"], False)
        probe = gui.run_command(path, "cpu-probe", {"iterations": 10000})
        self.assertIs(probe["inference_benchmark"], False)
        self.assertRegex(probe["checksum_hex"], r"^[0-9a-f]{16}$")
        self.assertEqual(probe["checksum_hex"], format(probe["checksum"], "016x"))

    def test_real_http_gui_routes_execute_native_cli(self):
        binary = os.environ.get("NODECALIPER_GUI_BINARY")
        if not binary:
            self.skipTest("Native release gate supplies binary path")
        path = gui.resolve_binary(binary)
        server = gui.LocalServer(path, expected_binary_identity=gui.binary_fingerprint(path))
        worker = threading.Thread(target=server.serve_forever,
                                  kwargs={"poll_interval": 0.05}, daemon=True)
        worker.start()
        try:
            for route, data, expected in (
                ("/api/inspect", {}, "hardware_snapshot"),
                ("/api/evaluate", {"model_bytes": 4294967296,
                                   "overhead_mib": 512, "reserve_mib": 1024},
                 "memory_budget_estimate"),
                ("/api/cpu-probe", {"iterations": 10000}, "cpu_integer_probe"),
            ):
                payload = json.dumps(data).encode("utf-8")
                request = Request(server.origin + route, method="POST", data=payload,
                                  headers={
                                      "Host": "127.0.0.1:{}".format(server.server_port),
                                      "Origin": server.origin,
                                      "X-NodeCaliper-Token": server.token,
                                      "Content-Type": "application/json",
                                  })
                with urlopen(request, timeout=10) as response:
                    self.assertEqual(response.status, 200)
                    document = json.loads(response.read())
                self.assertEqual(document["schema_version"], 1)
                self.assertEqual(document["kind"], expected)
                if route == "/api/evaluate":
                    self.assertIs(document["inference_verified"], False)
                if route == "/api/cpu-probe":
                    self.assertIs(document["inference_benchmark"], False)
        finally:
            server.shutdown()
            server.server_close()
            worker.join(timeout=5)


    def test_real_gguf_header_summary_and_structure_through_gui(self):
        binary = os.environ.get("NODECALIPER_GUI_BINARY")
        if not binary:
            self.skipTest("Native release gate supplies binary path")
        executable = gui.resolve_binary(binary)

        def gguf_string(value):
            encoded = value.encode("ascii")
            return struct.pack("<Q", len(encoded)) + encoded

        fixture = bytearray(b"GGUF")
        fixture.extend(struct.pack("<IQQ", 3, 1, 2))
        for key, value in (("general.name", "not-for-public-report"),
                           ("general.architecture", "llama")):
            fixture.extend(gguf_string(key))
            fixture.extend(struct.pack("<I", 8))
            fixture.extend(gguf_string(value))
        fixture.extend(gguf_string("private.tensor.name"))
        fixture.extend(struct.pack("<IQIQ", 1, 32, 2, 0))
        fixture.extend(bytes((-len(fixture)) % 32))
        fixture.extend(bytes(range(1, 19)))

        with tempfile.TemporaryDirectory(prefix="nodecaliper-gui-gguf-") as folder:
            model = Path(folder) / "synthetic.gguf"
            model.write_bytes(fixture)
            expected = {"model-header": "model_header",
                        "model-summary": "model_metadata_summary",
                        "model-validate": "gguf_structure_validation"}
            for action, kind in expected.items():
                result = gui.run_command(executable, action, {"path": str(model)})
                self.assertEqual(result["schema_version"], 1)
                self.assertEqual(result["kind"], kind)
                self.assertNotIn(str(model), json.dumps(result))
                self.assertNotIn("not-for-public-report", json.dumps(result))
            self.assertTrue(gui.run_command(executable, "model-validate",
                                            {"path": str(model)})["structure_validated"])
            corrupted = Path(folder) / "invalid.gguf"
            corrupted.write_bytes(b"BAD")
            with self.assertRaises(RuntimeError):
                gui.run_command(executable, "model-validate", {"path": str(corrupted)})

            server = gui.LocalServer(executable, expected_binary_identity=gui.binary_fingerprint(executable))
            worker = threading.Thread(target=server.serve_forever,
                                      kwargs={"poll_interval": 0.05}, daemon=True)
            worker.start()
            try:
                payload = json.dumps({"path": str(model)}).encode("utf-8")
                request = Request(server.origin + "/api/model-validate", method="POST",
                                  data=payload,
                                  headers={
                                      "Host": "127.0.0.1:{}".format(server.server_port),
                                      "Origin": server.origin,
                                      "X-NodeCaliper-Token": server.token,
                                      "Content-Type": "application/json",
                                  })
                with urlopen(request, timeout=15) as response:
                    self.assertEqual(response.status, 200)
                    body = response.read()
                self.assertTrue(json.loads(body)["structure_validated"])
                self.assertNotIn(str(model).encode("utf-8"), body)
            finally:
                server.shutdown()
                server.server_close()
                worker.join(timeout=5)


if __name__ == "__main__":
    unittest.main()
