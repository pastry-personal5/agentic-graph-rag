"""Regression tests for suite selection and failure reporting without services."""
import sys
import tempfile
import time
import unittest
from pathlib import Path
from unittest.mock import patch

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


if __name__ == "__main__":
    unittest.main()
