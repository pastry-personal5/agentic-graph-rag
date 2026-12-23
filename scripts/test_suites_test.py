"""Regression tests for suite selection and failure reporting without services."""
import contextlib
import io
import json
import signal
import sys
import tempfile
import time
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

import test_suites as suites


class SuiteSelection(unittest.TestCase):
    def test_group_and_explicit_selection(self):
        self.assertIn("browser", suites.expand("desktop"))
        self.assertEqual(suites.expand("queue,evidence,queue"), ["queue", "evidence"])
        with self.assertRaises(ValueError):
            suites.expand("unknown-suite")

    def test_changed_paths_select_owners_and_expand_shared_changes(self):
        selected, reasons = suites.select_paths(["crates/domain/src/evidence.rs"])
        self.assertEqual(set(selected), {"evidence", "db-analysis"})
        self.assertIn("evidence", reasons)
        selected, _ = suites.select_paths(["crates/library/src/neo4j/schema.rs"])
        self.assertIn("db-upgrade", selected)
        self.assertIn("browser", selected)
        self.assertNotIn("live-omlx", selected)

    def test_aggregate_exclusion_is_passed_to_native_runner(self):
        with tempfile.TemporaryDirectory() as directory, patch.object(suites, "ROOT", Path(directory)):
            run = suites.Run(False, {"evidence"})
            command = run.cargo_command("core")
            self.assertEqual(command[-3:], ["--", "--skip", "evidence::"])

    def test_zero_matches_and_failures_return_nonzero(self):
        with tempfile.TemporaryDirectory() as directory, patch.object(suites, "ROOT", Path(directory)):
            run = suites.Run(False, set())
            path = run.directory / "test.log"
            failures = []
            with path.open("wb") as log:
                status = run.execute([sys.executable, "-c", "print('test result: ok. 0 passed; 0 failed; 0 ignored;')"], log, failures)
                self.assertNotEqual(status, 0)
                status = run.execute([sys.executable, "-c", "print('synthetic failure'); raise SystemExit(7)"], log, failures)
                self.assertEqual(status, 7)
            self.assertIn("No selected tests executed", path.read_text())
            self.assertIn("synthetic failure", failures[-1]["excerpt"])


class Parallel(unittest.TestCase):
    def test_phases_order_and_membership(self):
        selected = ["live-omlx", "db-import", "core", "scale", "db-upgrade", "qml-browse"]
        self.assertEqual(suites.phases(selected), [
            # The upgrade suite restarts its server without retrying, so it runs alone.
            (["core", "db-upgrade", "qml-browse"], False),
            (["db-import"], True),
            (["live-omlx", "scale"], False),
        ])
        self.assertEqual(suites.phases(["core"]), [(["core"], False)])

    def test_jobs_must_be_positive(self):
        for value in ("0", "-1", "x"):
            with self.assertRaises(SystemExit), patch.object(sys, "argv", ["test_suites.py", "focused", "--suites", "core", "--jobs", value]):
                suites.main()

    def test_run_phase_keeps_order_reports_failures_and_errors(self):
        def fake(self, name):
            if name == "b":
                raise RuntimeError("worker crashed")
            time.sleep(0.05 if name == "a" else 0)
            return {"suite": name, "status": "failed" if name == "c" else "passed"}, name
        with tempfile.TemporaryDirectory() as directory, patch.object(suites, "ROOT", Path(directory)), \
             patch.object(suites.Run, "run_suite", fake), patch.object(suites.Run, "discover") as discover:
            results = suites.Run(False, set()).run_phase(["a", "b", "c"], 3)
        self.assertEqual([result["suite"] for result, _ in results], ["a", "b", "c"])
        self.assertEqual([result["status"] for result, _ in results], ["passed", "blocked", "failed"])
        self.assertIn("worker crashed", results[1][0]["reason"])
        discover.assert_called_once()

    def test_discovery_failure_blocks_suites_instead_of_crashing(self):
        def fake(self, name):
            self.rust_name(name)
            return {"suite": name, "status": "passed"}, name
        with tempfile.TemporaryDirectory() as directory, patch.object(suites, "ROOT", Path(directory)), \
             patch.object(suites.Run, "run_suite", fake), \
             patch.object(suites, "packages", side_effect=RuntimeError("discovery failed")) as packages:
            results = suites.Run(False, set()).run_phase(["a", "b"], 2)
        self.assertEqual([result["status"] for result, _ in results], ["blocked", "blocked"])
        self.assertIn("discovery failed", results[0][0]["reason"])
        packages.assert_called_once()

    def test_interrupt_cancels_queued_suites(self):
        started = []
        def fake(self, name):
            started.append(name)
            time.sleep(0.2)
            return {"suite": name, "status": "passed"}, name
        def interrupted(futures):
            raise KeyboardInterrupt
        with tempfile.TemporaryDirectory() as directory, patch.object(suites, "ROOT", Path(directory)), \
             patch.object(suites.Run, "run_suite", fake), patch.object(suites.Run, "discover"), \
             patch.object(suites.concurrent.futures, "as_completed", interrupted):
            run = suites.Run(False, set())
            with self.assertRaises(KeyboardInterrupt):
                run.run_phase(["a", "b", "c", "d"], 2)
        self.assertLessEqual(len(started), 2)
        self.assertTrue(run.stopping.is_set())


class Neo4jStart(unittest.TestCase):
    def test_start_retries_then_gives_up(self):
        import test_neo4j
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            ok = ({"NEO4J_CONF": str(root / "conf")}, root)
            with patch.object(test_neo4j, "launch", side_effect=[RuntimeError("port"), RuntimeError("port"), ok]) as launch, \
                 patch.object(test_neo4j, "stop"), patch.object(test_neo4j.shutil, "rmtree"), \
                 patch.object(test_neo4j, "installation", return_value=root):
                with test_neo4j.disposable_neo4j(None) as (env, yielded):
                    self.assertEqual(yielded, root)
            self.assertEqual(launch.call_count, 3)
            with patch.object(test_neo4j, "launch", side_effect=RuntimeError("port")), \
                 patch.object(test_neo4j, "installation", return_value=root):
                with self.assertRaises(RuntimeError):
                    with test_neo4j.disposable_neo4j(None):
                        pass


class Native(unittest.TestCase):
    """The Peekaboo suites' selection and retry rules, with a scripted Peekaboo."""

    def setUp(self):
        import test_native
        self.native = test_native
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.app = test_native.NativeApp(directory.name)
        self.app.process = Mock(pid=1, **{"poll.return_value": None})
        self.app.log = Mock()
        self.clicks = []
        for patcher in (patch.object(test_native, "peekaboo", self.peekaboo), patch.object(test_native, "POLL", 0),
                        patch.object(test_native, "CAPTURE_SECONDS", 0),
                        patch.object(test_native, "preflight")):
            patcher.start()
            self.addCleanup(patcher.stop)

    def peekaboo(self, *arguments):
        if arguments[:2] == ("window", "list"):
            return {"data": {"windows": [{"window_title": "", "window_id": 1}, {"window_title": "Main", "window_id": 2}]}}
        if arguments[0] == "see":
            self.assertIn(2, arguments)
            return {"data": {"snapshot_id": "s", "ui_elements": [{"identifier": "Main_QMLTYPE_9.go", "id": "elem_1", "is_enabled": True}]}}
        self.clicks.append(arguments)
        return self.replies.pop(0)

    def test_runs_only_when_named(self):
        for group in ("automated", "full", "quick", "desktop", "integration"):
            self.assertFalse(set(suites.NATIVE) & set(suites.expand(group)))
        self.assertFalse(set(suites.NATIVE) & set(suites.select_paths(["qml/MainWindow.qml", "scripts/test_native.py"])[0]))
        self.assertEqual(suites.expand("native"), list(suites.NATIVE))

    def test_click_repeats_only_when_it_never_reached_the_app(self):
        refused, sent = ({"outcome": {"mutation_dispatched": value}} for value in (False, True))
        self.replies = [refused, sent]
        self.app.click("Main", "go", lambda: True)
        self.assertEqual(len(self.clicks), 2)
        for reply in (sent, {"success": False, "error": {"message": "timed out"}}):
            self.clicks.clear()
            self.replies = [reply]
            with self.assertRaises(AssertionError):
                self.app.click("Main", "go", lambda: False, timeout=0)
            self.assertEqual(len(self.clicks), 1)
        self.replies = [refused] * self.native.CLICK_ATTEMPTS
        with self.assertRaises(RuntimeError):
            self.app.click("Main", "go", lambda: True)

    def test_broken_build_fails_with_its_output(self):
        with self.assertRaisesRegex(AssertionError, "(?s)failed with 3.*synthetic compile error"):
            self.app.build(sys.executable, "-c", "print('synthetic compile error'); raise SystemExit(3)")

    def test_screenshot_is_retried(self):
        def flaky(*arguments):
            if arguments[0] == "see":
                attempts.append(1)
                if len(attempts) == 2:
                    arguments[-1].write_bytes(b"png")
            return self.peekaboo(*arguments) if arguments[0] == "window" else {}
        attempts = []
        with patch.object(self.native, "peekaboo", flaky), patch.object(self.native, "CAPTURE_SECONDS", 5):
            self.assertEqual(self.app.capture("Main", "shot").read_bytes(), b"png")
        self.assertEqual(len(attempts), 2)

    def test_wait_stops_when_the_app_exits(self):
        self.app.process.poll.return_value = 3
        with self.assertRaisesRegex(AssertionError, "exited"):
            self.app.wait("anything", lambda: True)

    def test_sigterm_cleans_up_a_manual_script(self):
        self.addCleanup(signal.signal, signal.SIGTERM, signal.getsignal(signal.SIGTERM))
        self.app.process = None
        with patch.object(self.app, "build", side_effect=lambda *_: signal.raise_signal(signal.SIGTERM)), \
             patch.object(self.app, "close") as close, self.assertRaises(KeyboardInterrupt):
            self.app.__enter__()
        close.assert_called_once()
        self.app.log.close()

    def test_labels_keep_their_dots(self):
        elements = [{"identifier": "Main_QMLTYPE_9.go", "label": "Go"}, {"identifier": None, "label": "photo.jpg"}, {"label": None}]
        with patch.object(self.native, "peekaboo", return_value={"data": {"snapshot_id": "s", "ui_elements": elements}}):
            self.app.windows["Main"] = 2
            self.assertEqual(self.app.observe("Main")[1].keys(), {"go", "photo.jpg", ""})

    def test_missing_screenshot_blocks_only_when_the_session_is_unusable(self):
        with self.assertRaises(AssertionError):
            self.native.screenshot(self.app, "Main", "shot")
        with patch.object(self.native, "preflight", side_effect=RuntimeError("locked")), self.assertRaises(RuntimeError):
            self.native.screenshot(self.app, "Main", "shot")

    def test_app_closes_before_later_phases_and_a_failed_cleanup_keeps_the_report(self):
        def close():
            events.append("close")
            raise RuntimeError("still running")
        events = []
        app = Mock(close=close)
        app.__enter__ = Mock(return_value=app)
        with tempfile.TemporaryDirectory() as directory, patch.object(suites, "ROOT", Path(directory)), \
             patch.object(suites, "NativeApp", return_value=app), patch.dict(suites.CASES, setup=Mock()), \
             patch.object(suites.Run, "rust_name", side_effect=lambda _: events.append("scale") or ("core", "test")), \
             patch.object(suites, "disposable_neo4j", side_effect=RuntimeError("synthetic")), \
             patch.object(suites.os, "chdir"), patch.object(suites.os, "umask"), patch.object(suites.signal, "signal"), \
             patch.object(sys, "argv", ["test_suites.py", "focused", "--suites", "native-setup,scale"]), \
             contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(suites.main(), 1)
            report = json.loads(next(Path(directory).glob("target/test-runs/run-*/report.json")).read_text())
        self.assertEqual(events, ["close", "scale"])
        self.assertEqual(report["cleanup_errors"], ["still running"])
        self.assertEqual(report["results"][0]["status"], "passed")

    def test_missing_prerequisite_blocks_and_failure_discards_the_app(self):
        with tempfile.TemporaryDirectory() as directory, patch.object(suites, "ROOT", Path(directory)):
            run = suites.Run(False, set())
            for error, status in ((RuntimeError("locked"), "blocked"), (AssertionError("wrong"), "failed")):
                with patch.object(suites.NativeApp, "__enter__", side_effect=error):
                    self.assertEqual(run.run_suite("native-setup")[0]["status"], status)
            app = Mock()
            app.__enter__ = Mock(return_value=app)
            with patch.object(suites, "NativeApp", return_value=app), \
                 patch.dict(suites.CASES, setup=Mock(side_effect=AssertionError("wrong"))):
                self.assertEqual(run.run_suite("native-setup")[0]["status"], "failed")
            app.close.assert_called_once()
            self.assertIsNone(run.native)


if __name__ == "__main__":
    unittest.main()
