# Parallel database suites — design

Status: Implemented

## Intent

Full validation should be cheap enough that the owner and coding agents run it routinely. The database suites take about 17 minutes because they run one after another, each scenario on its own fresh Neo4j server. Running several suites at once keeps that isolation and cuts the wall time to about a quarter.

## Goals

- Run up to `JOBS` database suites at the same time. The default is 4, and `JOBS=1` restores sequential runs.
- Apply the default to every runner command that selects database suites: `make test-full`, `make test-focused` and `make test-changed`.
- Keep one fresh, private Neo4j server per scenario.

## Non-goals and anti-goals

- No sharing of a Neo4j server between scenarios.
- No change to test code, suite membership, selectors or the report format.
- Parallel runs must not change a suite's result, its log contents, or the report's suite order. A failure must stay as easy to read as it is today.

## Constraints

- Leave `scale` sequential, because it measures step timing. Leave the live suites (`live-db`) sequential, because they call real providers.
- The quick suites (core, desktop, QML, browser) keep running sequentially before the database suites.
- The machine has 128 GB of memory and 18 cores. Each server uses about 1 GB.

## Approaches

| Approach | Trade-off | Decision |
| --- | --- | --- |
| A. Run whole database suites at once; scenarios within a suite stay sequential | Small runner change; logs and reports keep their shape. The slowest suite (about 2 minutes) sets the floor | **Chosen by the owner** |
| B. Run individual scenarios from one shared queue | Slightly better balance; needs per-scenario logs merged back into suites | Rejected: more code for a small gain |
| C. Each test starts its own server inside one `cargo test` process | Rewrites every scenario | Rejected |

## Design

- `scripts/test_suites.py` splits the selected suites into three groups and runs them in this order:
  1. Quick suites, sequentially.
  2. `database` suites, through a pool of `JOBS` workers. `db-upgrade` runs in the first phase instead, because it stops and restarts its server for a dump without a retry, and a parallel start could take the port it frees. Ctrl-C cancels queued suites, and running ones stop before their next scenario.
  3. `live-db` and `expensive-db` suites, sequentially.
- Each worker runs one suite with its own copy of the runner's per-suite state: failures, log path and commands. Today that state lives on the shared runner object (`self.failures`), so it moves into the suite run.
- Rust test discovery (`rust_name`) runs once before the pool starts, so workers never build or list tests at the same time.
- A progress line prints as each suite finishes. The final summary and `report.json` list suites in catalog order.
- `JOBS` comes from the environment and the Makefile, with a default of 4. Values below 1 are rejected. `make test-list` documents it.
- `disposable_neo4j` retries a start that fails, up to 3 times with fresh ports, to cover two servers picking the same free port at the same moment.

## Left to the builder

- How the runner parses `JOBS` and passes it through the Makefile, following the existing `SUITES`/`EXCLUDE` pattern.
- Whether the pool uses `concurrent.futures.ThreadPoolExecutor`. The work is waiting on subprocesses, so threads are enough.
- Unit coverage in `scripts/test_suites_test.py`: grouping, catalog-order output and `JOBS` validation.
- Updating the contribution guide's runner section with `JOBS`.
