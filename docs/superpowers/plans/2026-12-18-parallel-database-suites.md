# Parallel Database Suites Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Run up to `JOBS` (default 4) database suites at once, each scenario still on its own fresh Neo4j server.

**Architecture:** `scripts/test_suites.py` runs selected suites in three phases: quick suites sequentially, `database`/`upgrade` suites through a thread pool, then live and expensive suites sequentially. Per-suite state moves out of the shared `Run` object so workers don't share it. `scripts/test_neo4j.py` retries a failed server start on fresh ports.

**Tech Stack:** Python 3 standard library (`concurrent.futures`, `argparse`, `unittest`), GNU Make.

**Spec:** `docs/superpowers/specs/2026-12-18-parallel-database-suites-design.md`

## Global Constraints

- Default `JOBS` is 4; `JOBS=1` restores sequential runs; values below 1 are rejected.
- Only `database` and `upgrade` levels run in parallel. `live`, `live-db` and `expensive-db` run sequentially, last. Everything else runs sequentially, first.
- One fresh private Neo4j server per scenario; scenarios within a suite stay sequential.
- `report.json` keeps its shape, with suites in catalog (selection) order.
- Test-run commands go through the `test-runner` agent, not the shell.
- No per-task commits: this work is committed on main together with the pending test move, after validation.

## Review Focus

- `JOBS=0`, `JOBS=-1` or `JOBS=x` exits with an argument error before any suite starts. Pinned in Task 2.
- One failing parallel suite neither stops the others nor hides its failure. Every suite's result is reported and the exit code is nonzero. Pinned in Task 2.
- An unexpected exception inside a worker is reported as that suite's `blocked` result instead of crashing the run or hanging the pool. Pinned in Task 2.
- Rust test discovery runs once, before workers start, so workers don't race to fill `rust_names`. Pinned in Task 2.
- A Neo4j start that fails twice and then succeeds still yields a working server and cleans up the failed roots; three failures raise. Pinned in Task 3.

---

### Task 1: Per-suite state

**Files:**
- Modify: `scripts/test_suites.py`
- Test: `scripts/test_suites_test.py`

**Interfaces:**
- Produces: `Run.execute(self, command, log, failures, env=None) -> int`, which appends failure dicts to the given `failures` list. `Run.run_suite(self, name) -> tuple[dict, str]` returns the report entry and the text that used to be printed (status line, reason and failure excerpts) without printing it. `Run.failures` and `Run.results` are removed.

- [ ] **Step 1: Update the failing test**

In `test_zero_matches_and_failures_return_nonzero`, create `failures = []`, pass it as the third argument to both `run.execute` calls, and assert `"synthetic failure" in failures[-1]["excerpt"]`.

- [ ] **Step 2: Run it to verify it fails**

Run (via test-runner): `cd scripts && python3 -B test_suites_test.py`
Expected: FAIL, `execute()` takes no `failures` argument.

- [ ] **Step 3: Implement**

Change `execute` to the signature above. In `run_suite`, use a local `failures = []`, pass it to every `execute` call, put it in the result dict, build the output text into a string instead of printing, and return `(result, text)`. In `main`, keep a `results` list, print `text` after each suite, and write `results` to the report.

- [ ] **Step 4: Run it to verify it passes**

Run (via test-runner): `cd scripts && python3 -B test_suites_test.py`
Expected: OK (4 tests).

### Task 2: Phases, pool and `JOBS`

**Files:**
- Modify: `scripts/test_suites.py`, `Makefile`, `docs/contribution-guide.md`
- Test: `scripts/test_suites_test.py`

**Interfaces:**
- Consumes: `Run.run_suite(name) -> (dict, str)` from Task 1.
- Produces:
  - `PARALLEL = {"database", "upgrade"}` and `LAST = {"live", "live-db", "expensive-db"}`.
  - `phases(selected: list[str]) -> list[tuple[list[str], bool]]` returns `[(first, False), (parallel, True), (last, False)]`, omitting empty phases. Each list keeps catalog order.
  - `Run.discover(self) -> None` fills `rust_names` once (the body moves from `rust_name`).
  - `Run.run_phase(self, names: list[str], jobs: int) -> list[tuple[dict, str]]` returns results in the order of `names`.
  - The `--jobs` argument.

- [ ] **Step 1: Write the failing tests**

```python
class Parallel(unittest.TestCase):
    def test_phases_order_and_membership(self):
        selected = ["live-omlx", "db-import", "core", "scale", "db-upgrade", "qml-browse"]
        self.assertEqual(suites.phases(selected), [
            (["core", "qml-browse"], False),
            (["db-import", "db-upgrade"], True),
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
```

Add `import time` to the test module.

- [ ] **Step 2: Run them to verify they fail**

Run (via test-runner): `cd scripts && python3 -B test_suites_test.py`
Expected: FAIL, `phases` and `run_phase` are not defined and `--jobs` is unrecognized.

- [ ] **Step 3: Implement**

- `phases`: group by `SUITES[name].level`.
- `run_phase`:
  - Calls `self.discover()` once when `jobs > 1`, then runs `run_suite` through `concurrent.futures.ThreadPoolExecutor(max_workers=jobs)`.
  - Prints `"{name}: done"` progress lines as futures complete. A worker exception becomes `({"suite": name, "status": "blocked", "reason": str(error), ...}, text)` using the normal result keys.
  - With `jobs == 1`, runs sequentially.
- `main`:
  - Adds `--jobs`, an int with default `int(os.environ.get("JOBS", 4))`, rejected through `parser.error` when below 1. A non-integer is rejected by argparse.
  - Runs each phase: sequential phases print each suite's text as it finishes. The parallel phase prints texts in catalog order after the pool.
- `list` mode: after the `Groups:` line, print `Database suites run JOBS at a time (default 4); live suites and scale run alone.`
- `Makefile`: add `JOBS ?= 4` beside `SUITES`/`EXCLUDE`, pass `--jobs "$(JOBS)"` on every `test_suites.py` run line, and add "optional JOBS (default 4)" to the `test-focused` help text.
- `docs/contribution-guide.md`: in the runner section, one sentence saying that database suites run `JOBS` at a time (default 4), that `JOBS=1` runs them one by one, and that live suites and `scale` always run alone.

- [ ] **Step 4: Run them to verify they pass**

Run (via test-runner): `cd scripts && python3 -B test_suites_test.py && python3 -B ../scripts/check_docs.py`
Expected: OK (7 tests); documentation 0 issues.

### Task 3: Retry a failed Neo4j start

**Files:**
- Modify: `scripts/test_neo4j.py`
- Test: `scripts/test_suites_test.py`

**Interfaces:**
- Produces: `launch(log, home) -> tuple[dict, Path]`. It creates the root, ports, configuration and password, starts the server, waits for readiness, and returns `(env, root)`. On failure it stops anything it started, removes its root and re-raises. `disposable_neo4j(log)` calls `launch` up to `ATTEMPTS = 3` times, catching `RuntimeError` and `subprocess.SubprocessError`, and then yields as before.

- [ ] **Step 1: Write the failing test**

```python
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
```

- [ ] **Step 2: Run it to verify it fails**

Run (via test-runner): `cd scripts && python3 -B test_suites_test.py`
Expected: FAIL, `test_neo4j` has no `launch` or `installation`.

- [ ] **Step 3: Implement**

- Split `disposable_neo4j` into `installation() -> Path`, which holds the existing home and CLI check, plus `launch(log, home)` and the retry loop.
- Keep the existing body, `stop` and its PID guard unchanged inside `launch` and the `finally` block.
- Update the module docstring to mention the retry.

- [ ] **Step 4: Run it to verify it passes**

Run (via test-runner): `cd scripts && python3 -B test_suites_test.py`
Expected: OK (8 tests).

### Task 4: Validate

- [ ] **Step 1:** Run (via test-runner) `make test-focused SUITES=integration,db-receipts,db-import-repair`. Expected: every database suite passes. Total time is at most about a third of the sequential 1,005 s.
- [ ] **Step 2:** Run (via test-runner) `JOBS=1 make test-focused SUITES=db-init,db-browse`. Expected: both pass, run one after another.
- [ ] **Step 3:** Run (via test-runner) `make check`. Expected: pass.
- [ ] **Step 4:** Confirm no `/private/tmp/agentic-m37-*` roots remain after the runs.
