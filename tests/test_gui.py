# SPDX-License-Identifier: MPL-2.0
"""Tests for the private local GUI, including real CLI smoke on native gates."""
from __future__ import annotations
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import threading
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

    def test_child_errors_never_expose_paths(self):
        failed = subprocess.CompletedProcess([], 2, b"", b"C:\\private\\credentials")
        with patch.object(gui.subprocess, "run", return_value=failed):
            with self.assertRaises(RuntimeError) as error:
                gui.run_command(Path("unused"), "inspect", {})
            self.assertNotIn("private", str(error.exception))

    def test_schema_mismatch_is_rejected(self):
        bad = subprocess.CompletedProcess([], 0, b'{"schema_version":1,"kind":"other"}', b"")
        with patch.object(gui.subprocess, "run", return_value=bad):
            with self.assertRaises(RuntimeError):
                gui.run_command(Path("unused"), "inspect", {})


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
            status, _, _ = self.request("/api/inspect", {"padding": "X" * 2500})
            self.assertEqual(status, 413)
            runner.assert_not_called()

    def test_get_cannot_run_commands(self):
        status, _, _ = self.request("/api/cpu-probe")
        self.assertEqual(status, 404)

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
        with patch.object(gui.subprocess, "run") as runner:
            status, _, _ = self.request("/api/evaluate", {"model_bytes": -1})
            self.assertEqual(status, 400)
            runner.assert_not_called()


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


if __name__ == "__main__":
    unittest.main()
