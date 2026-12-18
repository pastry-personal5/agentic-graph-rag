"""Regression tests for suite selection and failure reporting without services."""
import sys
import tempfile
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
            with path.open("wb") as log:
                status = run.execute([sys.executable, "-c", "print('test result: ok. 0 passed; 0 failed; 0 ignored;')"], log)
                self.assertNotEqual(status, 0)
                status = run.execute([sys.executable, "-c", "print('synthetic failure'); raise SystemExit(7)"], log)
                self.assertEqual(status, 7)
            self.assertIn("No selected tests executed", path.read_text())
            self.assertIn("synthetic failure", run.failures[-1]["excerpt"])


if __name__ == "__main__":
    unittest.main()
