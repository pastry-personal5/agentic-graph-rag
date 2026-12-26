#!/usr/bin/env python3
"""Select native test suites, capture diagnostics, and report actual results."""

import argparse
import concurrent.futures
from dataclasses import dataclass
import json
import os
from pathlib import Path
import re
import shlex
import signal
import subprocess
import sys
import tempfile
import threading
import time
from functools import cache

from test_native import CASES, MAIN, NativeApp
from test_neo4j import disposable_neo4j

ROOT = Path(__file__).resolve().parent.parent
QT = ("cxx-qt", "cxx-qt-build", "qt-build-utils")


@cache
def packages():
    """Map each workspace package to its directory and whether it links Qt."""
    cargo = os.environ.get("CARGO", "cargo")
    root = Path(__file__).resolve().parent.parent
    metadata = json.loads(subprocess.check_output(
        [cargo, "metadata", "--no-deps", "--format-version", "1"], cwd=root))
    return {package["name"]: (Path(package["manifest_path"]).parent.relative_to(root).as_posix(),
                              any(dependency["name"] in QT for dependency in package["dependencies"]))
            for package in metadata["packages"]}


def level_packages(level):
    """Qt-free packages run as core; Qt-linked ones as rust-desktop."""
    return [name for name, (_, qt) in packages().items() if qt == (level == "rust")]


def path_level(path):
    for directory, qt in packages().values():
        if directory != "." and path.startswith(directory + "/"):
            return "rust" if qt else "core"
    return "rust" if path.startswith("src/") else None


@dataclass(frozen=True)
class Suite:
    level: str
    selectors: tuple[str, ...]
    paths: tuple[str, ...]
    requirement: str
    package: str | None = None


# Native selectors are case names (Neo4j, Peekaboo), test prefixes (Rust), or QML files.
SUITES = {
    "core": Suite("core", ("",), ("crates/",), "Rust only"),
    "queue": Suite("core", ("jobs::",), ("crates/domain/src/jobs/",), "Rust only"),
    "evidence": Suite("core", ("evidence::",), ("crates/domain/src/evidence",), "Rust only"),
    "ai-policy": Suite("core", ("ai::",), ("crates/domain/src/ai",), "Rust only"),
    "rust-desktop": Suite("rust", ("",), ("src/", "build.rs"), "Qt and macOS native tools; local scripted adapters"),
    "preferences": Suite("core", ("preferences::",), ("crates/ai/src/preferences.rs",), "SQLite", "agr-ai"),
    "ai-adapter": Suite("core", ("backends::", "photo_text::", "prompts::", "evidence::prompt_tests::", "exchanges::"), ("crates/ai/", "crates/domain/src/photo_text.rs", "crates/domain/src/prompts.rs", "assets/prompts/"), "scripted provider"),
    "source": Suite("core", ("",), ("crates/takeout/",), "synthetic archives", "agr-takeout"),
    "media": Suite("rust", ("",), ("crates/media/", "tests/fixtures/"), "Native media decoding", "agr-media"),
    "geo": Suite("core", ("",), ("crates/places/",), "SQLite, scripted HTTP, macOS clock", "agr-places"),
    "viewer": Suite("rust", ("viewer_controller::", "viewer_playback::", "webengine::"), ("src/viewer", "src/webengine.rs", "src/keep_drawing"), "Qt build"),
    "qml-corrections": Suite("qml", ("tst_CorrectionSheet.qml",), ("qml/Correction", "tests/tst_CorrectionSheet.qml"), "Qt Quick"),
    "qml-graph": Suite("qml", ("tst_Graph.qml",), ("qml/Graph", "qml/graph-labels.js", "tests/tst_Graph.qml"), "Qt Quick"),
    "qml-ask": Suite("qml", ("tst_Ask.qml",), ("qml/Ask", "tests/tst_Ask.qml"), "Qt Quick"),
    "ask": Suite("core", ("ask::", "execution::ask_tests::"), ("crates/domain/src/ask.rs", "crates/workflows/src/ask.rs", "crates/library/src/ask.rs", "crates/ai/src/execution.rs"), "Rust only"),
    "qml-transfers": Suite("qml", ("tst_TransferConfirmation.qml",), ("qml/Transfer", "qml/HistoricalBadge", "tests/tst_TransferConfirmation.qml"), "Qt Quick"),
    "qml-search": Suite("qml", ("tst_LibrarySearch.qml",), ("qml/Search", "qml/BulkRemovalSheet", "tests/tst_LibrarySearch.qml"), "Qt Quick"),
    "qml-browse": Suite("qml", ("tst_Browse.qml",), ("qml/Browse", "qml/CaptureDateTree", "qml/ThemeList", "qml/Concept", "qml/RemovedItems", "qml/RemoveItemSheet", "tests/tst_Browse.qml"), "Qt Quick"),
    "qml-import": Suite("qml", ("tst_ImportJobs.qml",), ("qml/Import", "qml/Job", "qml/GoogleAccountField", "qml/CapturePlaceSheet", "tests/tst_ImportJobs.qml"), "Qt Quick"),
    "qml-status": Suite("qml", ("tst_Status.qml",), ("qml/Status", "tests/tst_Status.qml"), "Qt Quick"),
    "qml-index": Suite("qml", ("tst_IndexSetup.qml",), ("qml/Index", "tests/tst_IndexSetup.qml"), "Qt Quick"),
    "qml-analysis": Suite("qml", ("tst_analyze.qml",), ("qml/Analyze", "tests/tst_analyze.qml"), "Qt Quick"),
    "qml-review": Suite("qml", ("tst_Review.qml",), ("qml/Review", "tests/tst_Review.qml"), "Qt Quick"),
    "qml-update": Suite("qml", ("tst_UpdateSetup.qml",), ("qml/Update", "tests/tst_UpdateSetup.qml"), "Qt Quick"),
    "qml-settings": Suite("qml", ("tst_Settings.qml",), ("qml/Settings", "qml/OllamaSettingsSheet", "qml/OmlxSettingsSheet", "qml/ShortcutEditor", "tests/tst_Settings.qml"), "Qt Quick"),
    "qml-shell": Suite("qml", ("tst_MainWindow.qml", "tst_LibrarySetup.qml", "tst_SlideshowBar.qml", "tst_FindPhotos.qml"), ("qml/Main", "qml/Workspace", "qml/Sidebar", "qml/BottomPane", "qml/Library", "qml/SlideshowBar", "qml/FindPhotos", "qml/ActionTarget", "qml/ActionRow", "qml/RowList", "tests/tst_MainWindow.qml"), "Qt Quick"),
    "browser": Suite("browser", ("tst_GooglePhotosBrowser.qml",), ("qml/GooglePhotosBrowser.qml", "src/webengine", "src/viewer", "tests/viewer_server.py", "tests/tst_GooglePhotosBrowser.qml"), "Qt WebEngine and loopback server"),
}


def database(name, selectors, paths, level="database"):
    SUITES[name] = Suite(level, tuple(selectors.split()), tuple(paths.split()), "fresh disposable Neo4j" + (", live backend" if level == "live-db" else ""))


database("db-init", "disposable_neo4j_recovers_planned_initialization", "crates/library/src/neo4j crates/library/src/settings crates/library/src/writable crates/library/src/native crates/library/src/lib.rs crates/domain/src/library.rs")
database("db-upgrade", "disposable_neo4j_upgrades_a_previous_library", "crates/library/src/neo4j crates/library/src/writable crates/domain/src/library.rs", "upgrade")
database("db-import", "disposable_neo4j_imports_and_recovers", "crates/workflows/src/import crates/workflows/src/tests/ crates/library/src/imports crates/library/src/merge crates/library/src/writes")
database("db-receipts", "disposable_neo4j_import_interruptions disposable_neo4j_update_receipts disposable_neo4j_update_preserves_interrupted_order", "crates/library/src/imports crates/library/src/updates crates/library/src/writes")
database("db-import-repair", "disposable_neo4j_import_duplicate_report disposable_neo4j_import_thumbnail_repair", "crates/library/src/duplicates crates/library/src/writable crates/workflows/src/tests/import/reports crates/workflows/src/tests/import/recovery")
database("db-jobs", "disposable_neo4j_runs_the_job_queue disposable_neo4j_accounts_for_ai_tasks", "crates/workflows/src/runner src/job_worker crates/workflows/src/import/runner crates/library/src/jobs crates/library/src/tasks crates/library/src/describe crates/domain/src/jobs/")
database("db-describe", "disposable_neo4j_publishes_photo_pairs disposable_neo4j_describes_original_sources disposable_neo4j_describes_takeout_videos disposable_neo4j_resumes_legacy_frame_recipe disposable_neo4j_waits_for_a_video_assignment_without_holding_photos disposable_neo4j_meters_and_recovers_video_frames disposable_neo4j_fences_video_frames_on_removal_and_cancel disposable_neo4j_describes_videos_from_archives_once disposable_neo4j_stops_video_work_when_the_export_changes", "crates/workflows/src/describe crates/ai/src/preferences crates/ai/src/backends crates/ai/src/execution crates/library/src/tasks crates/library/src/describe crates/media/")
database("db-analysis", "disposable_neo4j_analyzes_photos disposable_neo4j_links_corroborated_people disposable_neo4j_repairs_mismatched_claims disposable_neo4j_drops_video_evidence_from_a_superseded_rendition disposable_neo4j_reuses_verified_video_findings_after_repair", "crates/workflows/src/analyze crates/ai/src/execution crates/ai/src/preferences crates/library/src/analysis crates/library/src/tasks crates/library/src/describe crates/domain/src/evidence")
database("db-review", "disposable_neo4j_reviews_photos disposable_neo4j_reviews_video_frames disposable_neo4j_keeps_review_fixes_through_reanalysis disposable_neo4j_reviews_web_findings disposable_neo4j_bounds_review_merges disposable_neo4j_review_never_returns_refused_values disposable_neo4j_undoes_reviews", "crates/workflows/src/review crates/library/src/review crates/library/src/corrections crates/library/src/analysis crates/library/src/tasks crates/library/src/previews crates/domain/src/review.rs")
database("db-web", "disposable_neo4j_saves_web_lookups disposable_neo4j_clears_the_web_cache disposable_neo4j_web_links_follow_their_subject disposable_neo4j_removes_links_with_a_corroborating_photo disposable_neo4j_shows_web_sources disposable_neo4j_searches_while_analyzing disposable_neo4j_searches_for_neighbors_once disposable_neo4j_links_things_that_a_decision_holds disposable_neo4j_keeps_a_label_apart_from_its_name disposable_neo4j_resumes_every_web_step disposable_neo4j_ends_web_steps_safely disposable_neo4j_falls_back_to_wikipedia disposable_neo4j_never_searches_with_a_backend_that_acts", "crates/library/src/web crates/library/src/analysis crates/library/src/corrections crates/library/src/tasks crates/workflows/src/analyze crates/domain/src/web.rs crates/domain/src/evidence/web.rs crates/domain/src/jobs/tasks.rs")
database("db-places", "disposable_neo4j_resumes_capture_place disposable_neo4j_resolves_sidecar_and_video_places disposable_neo4j_resumes_update_capture_place disposable_neo4j_skips_import_capture_places", "crates/places/ crates/library/src/places crates/workflows/src/import/runner")
database("status-scale", "disposable_neo4j_measures_status_coverage", "", "expensive-db")
database("db-status", "disposable_neo4j_reads_status_coverage", "crates/library/src/status.rs crates/domain/src/status.rs crates/library/src/places.rs")
database("db-index", "disposable_neo4j_indexes_and_retrieves_photos", "crates/library/src/similarity crates/workflows/src/index.rs crates/workflows/src/tests/index.rs crates/domain/src/similarity.rs")
database("similarity-scale", "disposable_neo4j_scales_similarity_reader", "", "expensive-db")
database("db-corrections", "disposable_neo4j_applies_owner_corrections disposable_neo4j_resolves_correction_merge disposable_neo4j_preserves_choices_for_rolled_back_merge_target disposable_neo4j_analyze_respects_owner_correction_races", "crates/library/src/corrections crates/domain/src/corrections.rs")
database("db-graph", "disposable_neo4j_projects_graph_neighborhoods disposable_neo4j_expands_concepts", "crates/library/src/graph crates/domain/src/graph.rs")
database("graph-scale", "disposable_neo4j_measures_graph_pages", "", "expensive-db")
database("db-ask", "disposable_neo4j_queries_ask_with_scoped_evidence disposable_neo4j_asks_about_shown_places disposable_neo4j_investigates_ask_and_reconciles_attempts", "crates/library/src/ask.rs crates/workflows/src/ask.rs crates/domain/src/ask.rs")
database("db-search", "disposable_neo4j_searches_current_library disposable_neo4j_searches_by_concept", "crates/library/src/search crates/domain/src/search src/browse_controller/search")
database("db-themes", "disposable_neo4j_groups_findings_into_themes disposable_neo4j_counts_items_by_concept disposable_neo4j_themes_follow_corrections disposable_neo4j_themes_follow_review_fixes", "crates/library/src/themes crates/domain/src/themes.rs")
database("db-concepts", "disposable_neo4j_labels_follow_every_write disposable_neo4j_saves_owner_placements disposable_neo4j_removal_forgets_labels disposable_neo4j_concepts_place_batches_by_use disposable_neo4j_concepts_keep_logs_of_other_batches disposable_neo4j_concepts_forget_an_item_removed_during_its_call disposable_neo4j_concepts_never_resend_a_removed_item disposable_neo4j_concepts_keep_owner_choices disposable_neo4j_concepts_recover_from_bad_replies disposable_neo4j_concepts_stop_and_cancel", "crates/library/src/concepts crates/library/src/tasks crates/workflows/src/concepts assets/prompts/place_concepts.yaml crates/domain/src/concepts.rs assets/concepts.tsv")
database("themes-scale", "disposable_neo4j_measures_themes", "", "expensive-db")
database("search-scale", "disposable_neo4j_measures_photo_search", "", "expensive-db")
database("db-browse", "disposable_neo4j_browses_capture_time disposable_neo4j_hides_historical_records", "crates/library/src/browse crates/library/src/viewer_browse src/browse_worker crates/domain/src/browse.rs")
database("db-transfers", "disposable_neo4j_matches_transfers disposable_neo4j_records_transfers", "crates/library/src/transfers crates/domain/src/transfers.rs crates/library/src/duplicates.rs")
database("transfers-scale", "disposable_neo4j_measures_transfers", "", "expensive-db")
database("db-update", "disposable_neo4j_updates_the_library", "crates/library/src/updates crates/library/src/sessions src/library_tests/update src/viewer_playback src/library_update crates/domain/src/update")
database("db-restart", "disposable_neo4j_recovers_foreground_update_after_restart", "crates/library/src/sessions src/job_worker crates/library/src/writable", "database")
database("db-removal", "disposable_neo4j_removes_shared_items disposable_neo4j_runs_bulk_removal disposable_neo4j_reimports_removed_photos", "crates/library/src/removal crates/library/src/merge src/library_tests/removal crates/domain/src/removal.rs crates/library/src/tasks")
database("db-import-items", "disposable_neo4j_steps_through_import_items", "crates/library/src/imports crates/library/src/browse")
database("import-items-scale", "disposable_neo4j_measures_import_items", "", "expensive-db")
database("db-follow-up", "disposable_neo4j_adds_one_follow_up_to_an_import_or_update disposable_neo4j_adds_a_follow_up_only_when_a_run_is_done disposable_neo4j_leaves_changed_items_out_of_a_follow_up disposable_neo4j_adds_one_review_to_an_analysis disposable_neo4j_runs_a_follow_up_like_any_job", "crates/library/src/follow_up crates/library/src/jobs crates/library/src/analysis crates/library/src/review.rs crates/workflows/src/tests/jobs/follow_up")
database("db-history", "disposable_neo4j_deletes_import_history_entries", "crates/library/src/jobs crates/library/src/imports crates/workflows/src/tests/jobs/history")
database("live-codex", "disposable_neo4j_describes_takeout_videos_with_codex", "", "live-db")
database("live-ask", "disposable_neo4j_qualifies_ask_omlx", "", "live-db")
database("live-omlx", "disposable_neo4j_checks_omlx_webp_input disposable_neo4j_describes_original_takeout_with_omlx disposable_neo4j_describes_takeout_videos_with_omlx disposable_neo4j_captures_analyze_omlx disposable_neo4j_reviews_with_omlx", "", "live-db")
database("live-concepts", "disposable_neo4j_places_labels_with_omlx", "", "live-db")
SUITES["live-ollama"] = Suite("live-db", ("disposable_neo4j_checks_ollama_photo_input", "disposable_neo4j_describes_original_takeout_with_ollama", "disposable_neo4j_analyzes_with_ollama"), (), "fresh disposable Neo4j, live backend (optional in Phases 1 and 2)")
# Uses Tavily only when TAVILY_API_KEY is set. The results are private and stay in the suite log.
database("live-web", "disposable_neo4j_researches_with_omlx", "", "live-db")
database("scale", "disposable_neo4j_measures_update_steps", "", "expensive-db")
SUITES["live-geoapify"] = Suite("live", ("geoapify_qualifies_one_public_coordinate",), (), "Geoapify credential and HTTPS")
# Each sends the 11 public pilot searches. Their results are private and stay in the suite log.
SUITES["live-wikipedia"] = Suite("live", ("wikipedia_answers_the_public_pilot",), (), "HTTPS")
SUITES["live-tavily"] = Suite("live", ("tavily_answers_the_public_pilot",), (), "Tavily credential with free searches left, and HTTPS")

# These drive the visible desktop, so they run only when named: no paths select them.
for case in CASES:
    SUITES[f"native-{case}"] = Suite("native", (case,), (), "Peekaboo, unlocked macOS session, fresh disposable Neo4j")

NATIVE = tuple(name for name, suite in SUITES.items() if suite.level == "native")
QML = tuple(name for name, suite in SUITES.items() if suite.level == "qml")
DB = tuple(name for name, suite in SUITES.items() if suite.level in ("database", "upgrade") and name not in ("db-receipts", "db-import-repair"))
GROUPS = {"quick": ("core",), "desktop": QML + ("browser",), "integration": DB, "native": NATIVE,
          "automated": ("core", "rust-desktop") + QML + ("browser",),
          "full": ("core", "rust-desktop") + QML + ("browser",) + DB}


def expand(expression):
    selected = []
    for name in filter(None, (item.strip() for item in expression.split(","))):
        if name not in SUITES and name not in GROUPS:
            raise ValueError(f"unknown suite {name!r}; use make test-list")
        selected.extend(GROUPS.get(name, (name,)))
    return list(dict.fromkeys(selected))


def select_paths(paths):
    chosen = set()
    reasons = {}
    shared = ("Cargo.toml", "Cargo.lock", "build.rs", "Makefile", "scripts/", "tests/Stub", "tests/fixtures/",
              "src/main.rs", "crates/library/src/lib.rs", "crates/library/src/neo4j", "crates/library/src/writes",
              "crates/library/src/settings", "crates/library/src/writable", "crates/domain/src/lib.rs")
    for path in sorted(filter(None, paths)):
        if path.startswith("docs/") or path in ("README.md", "AGENTS.md", "CLAUDE.md"):
            continue
        matches = [name for name, suite in SUITES.items() if name not in ("core", "rust-desktop")
                   and any(path.startswith(prefix) for prefix in suite.paths)]
        if path.startswith(shared) or not matches:
            matches = list(GROUPS["full"])
        elif path.startswith("qml/"):
            matches.append("qml-shell")
        elif (level := path_level(path)) and not any(SUITES[name].level == level for name in matches):
            matches.append("rust-desktop" if level == "rust" else "core")
        for name in matches:
            chosen.add(name)
            reasons.setdefault(name, []).append(path)
    if not chosen:
        chosen.add("core")
        reasons["core"] = ["no production paths changed; quick baseline"]
    return [name for name in SUITES if name in chosen], reasons


def changed_suites(base):
    paths = set()
    for args in (["diff", "--name-only", "-z", base], ["ls-files", "--others", "--exclude-standard", "-z"]):
        paths.update(subprocess.check_output(["git", *args], text=True).strip("\0").split("\0"))
    return select_paths(paths)


RUST_TOTAL = re.compile(r"test result: \w+\. (\d+) passed; (\d+) failed; (\d+) ignored;")
QML_TOTAL = re.compile(r"Totals: (\d+) passed, (\d+) failed, (\d+) skipped")


# Each scenario starts its own Neo4j server, so these suites can run side by side.
# The upgrade suite restarts its server without retrying, and a parallel start
# could take the port it frees, so it runs alone.
PARALLEL = {"database"}
# Timing and live provider suites run alone, after the rest.
LAST = {"live", "live-db", "expensive-db"}


def phases(selected):
    """Split the selection into sequential, parallel and final phases, in catalog order."""
    groups = [([name for name in selected if SUITES[name].level not in PARALLEL | LAST], False),
              ([name for name in selected if SUITES[name].level in PARALLEL], True),
              ([name for name in selected if SUITES[name].level in LAST], False)]
    return [group for group in groups if group[0]]


def totals(output, pattern):
    matches = pattern.findall(output)
    return tuple(sum(int(row[index]) for row in matches) for index in range(3))


class Run:
    def __init__(self, verbose, excluded):
        target = ROOT / "target/test-runs"
        target.mkdir(parents=True, exist_ok=True)
        self.directory = Path(tempfile.mkdtemp(prefix="run-", dir=target))
        self.verbose = verbose
        self.excluded = excluded
        self.rust_names = None
        self.discovery_error = None
        # Set on Ctrl-C so running suites stop before their next scenario.
        self.stopping = threading.Event()
        self.cargo = os.environ.get("CARGO", "cargo")
        self.native = None
        self.cleanup_errors = []

    def close(self):
        """Stop the shared app. Record a failure instead of raising it, so that
        it hides neither a suite's result nor the report."""
        if self.native:
            self.native, session = None, self.native
            try:
                session.close()
            except (OSError, RuntimeError, subprocess.SubprocessError) as error:
                self.cleanup_errors.append(str(error))
                print(f"native cleanup failed: {error}", flush=True)

    def run_native(self, case, log, failures):
        """Run one case in the app that selected native suites share."""
        try:
            if self.native is None:
                self.native = NativeApp(self.directory).__enter__()
            CASES[case](self.native)
            log.write(b"test result: ok. 1 passed; 0 failed; 0 ignored;\n")
            return 0
        except BaseException as error:
            # The next suite starts from a fresh app instead of this one's leftovers.
            if self.native and isinstance(error, AssertionError):
                self.native.capture(MAIN, f"native-{case}-failed")
            self.close()
            if not isinstance(error, (AssertionError, KeyError)):
                raise
            text = f"{type(error).__name__}: {error}"
            log.write(f"{text}\ntest result: FAILED. 0 passed; 1 failed; 0 ignored;\n".encode())
            failures.append({"command": ["make", "test-focused", f"SUITES=native-{case}"],
                             "excerpt": f"{text}\n  screenshots and native-session.log: {self.directory}"})
            return 1

    def cargo_command(self, level, selector="", ignored=False, package=None):
        command = [self.cargo, "test", "--quiet"]
        for name in [package] if package else level_packages(level):
            command += ["-p", name]
        if selector:
            command.append(selector)
        if ignored:
            command += ["--", "--ignored", "--exact"]
            if level == "expensive-db":
                command.append("--nocapture")
        elif not selector:
            skip = [prefix for name in self.excluded if SUITES[name].level == level for prefix in SUITES[name].selectors if prefix]
            if skip:
                command += ["--", *(arg for prefix in skip for arg in ("--skip", prefix))]
        return command

    def rust_name(self, suffix):
        """Find the one package and full test name that end with `suffix`."""
        self.discover()
        matches = [match for match in self.rust_names if match[1].rsplit("::", 1)[-1] == suffix]
        if len(matches) != 1:
            raise RuntimeError(f"{suffix}: expected exactly one test, found {len(matches)}")
        return matches[0]

    def discover(self):
        """List every package's tests once, before suites run in parallel."""
        if self.discovery_error:
            raise self.discovery_error
        if self.rust_names is None:
            try:
                self.rust_names = []
                with (self.directory / "discovery.log").open("w") as log:
                    for package in packages():
                        result = subprocess.run([self.cargo, "test", "--quiet", "-p", package, "--", "--list"],
                                                capture_output=True, text=True)
                        log.write(result.stdout + result.stderr)
                        if result.returncode:
                            raise RuntimeError("Rust test discovery failed; see discovery.log")
                        self.rust_names += [(package, line.removesuffix(": test")) for line in result.stdout.splitlines()
                                            if line.endswith(": test")]
            except Exception as error:
                # Every suite that needs a test name reports this as blocked.
                self.rust_names, self.discovery_error = None, error
                raise

    def run_phase(self, names, jobs):
        """Run suites up to `jobs` at a time; results keep the order of `names`."""
        def guarded(name):
            try:
                return self.run_suite(name)
            except Exception as error:  # A crashed worker must not hide the other suites.
                text = f"{name}: blocked\n  {error}"
                return {"suite": name, "status": "blocked", "passed": 0, "failed": 0, "skipped": 0,
                        "seconds": 0, "output_bytes": 0, "reason": str(error), "commands": [],
                        "failures": [], "live_provider_calls": 0, "live_provider_tokens": 0, "log": None}, text
        if jobs == 1:
            return [guarded(name) for name in names]
        try:
            self.discover()
        except Exception:
            pass  # Each suite reports the stored error as blocked.
        pool = concurrent.futures.ThreadPoolExecutor(max_workers=jobs)
        futures = {pool.submit(guarded, name): name for name in names}
        try:
            for future in concurrent.futures.as_completed(futures):
                print(f"{futures[future]}: done", flush=True)
        except KeyboardInterrupt:
            # Drop queued suites; running ones stop before their next scenario
            # and clean up their Neo4j servers on the way out.
            self.stopping.set()
            pool.shutdown(wait=True, cancel_futures=True)
            raise
        pool.shutdown()
        return [future.result() for future in futures]

    def execute(self, command, log, failures, env=None):
        log.write((f"\n$ {shlex.join(command)}\n").encode())
        log.flush()
        start = log.tell()
        result = subprocess.run(command, env=env, stdout=log, stderr=subprocess.STDOUT).returncode
        with open(log.name, "rb") as diagnostics:
            diagnostics.seek(start)
            output = diagnostics.read().decode(errors="replace")
        pattern = QML_TOTAL if "qmltestrunner" in command else RUST_TOTAL
        counts = totals(output, pattern)
        if result == 0 and counts[0] + counts[1] == 0:
            log.write(b"No selected tests executed.\n")
            result = 1
        if result:
            failures.append({"command": command, "excerpt": "\n".join(output.splitlines()[-20:])})
        return result

    def run_suite(self, name):
        suite = SUITES[name]
        start = time.monotonic()
        failures = []
        path = self.directory / f"{name}.log"
        commands = []
        status = "passed"
        reason = None
        with path.open("wb") as log:
            try:
                for selector in suite.selectors:
                    if self.stopping.is_set():
                        raise RuntimeError("interrupted")
                    if suite.level in ("core", "rust"):
                        command = self.cargo_command(suite.level, selector, package=suite.package)
                        commands.append(command)
                        result = self.execute(command, log, failures)
                    elif suite.level in ("qml", "browser"):
                        command = ["qmltestrunner", "-input", "tests/" + selector]
                        if suite.level == "browser":
                            command = [sys.executable, "tests/viewer_server.py", *command]
                        commands.append(command)
                        result = self.execute(command, log, failures, dict(os.environ, QT_QPA_PLATFORM=os.environ.get("QT_QPA_PLATFORM", "offscreen")))
                    elif suite.level == "native":
                        commands.append(["native", selector])
                        result = self.run_native(selector, log, failures)
                    else:
                        package, test = self.rust_name(selector)
                        command = self.cargo_command(suite.level, test, True, package)
                        if name in ("live-ask", "live-ollama", "live-omlx", "live-concepts", "live-codex", "live-web", "live-wikipedia", "live-tavily"):
                            command.append("--show-output")
                        commands.append(command)
                        if suite.level == "live":
                            result = self.execute(command, log, failures)
                        else:
                            # Pin the statistics that a large import leaves behind.
                            extra = "db.index_sampling.background_enabled=false\n" if name == "transfers-scale" else ""
                            with disposable_neo4j(log, extra) as (env, root):
                                if name == "db-init" and "AGR_FIXTURE_INTERRUPT" in os.environ:
                                    env["AGR_FIXTURE_INTERRUPT"] = os.environ["AGR_FIXTURE_INTERRUPT"]
                                if suite.level == "upgrade":
                                    env["AGR_FIXTURE_FROM"] = os.environ.get("AGR_FIXTURE_FROM", "18-populated")
                                result = self.execute(command, log, failures, env)
                                if suite.level == "upgrade" and result == 0:
                                    subprocess.run(["neo4j", "stop"], env=env, stdout=log, stderr=subprocess.STDOUT, check=True, timeout=120)
                                    backup = root / "backup"
                                    backup.mkdir(mode=0o700)
                                    subprocess.run(["neo4j-admin", "database", "dump", "neo4j", f"--to-path={backup}"], env=env, stdout=log, stderr=subprocess.STDOUT, check=True, timeout=120)
                                    subprocess.run(["neo4j", "start"], env=env, stdout=log, stderr=subprocess.STDOUT, check=True, timeout=120)
                                    env["AGR_FIXTURE_BACKUP"] = str(backup / "neo4j.dump")
                                    result = self.execute(command, log, failures, env)
                    if result:
                        status = "failed"
            except (OSError, RuntimeError, subprocess.SubprocessError) as error:
                if status != "failed":
                    status = "blocked"
                reason = str(error)
        output = path.read_text(errors="replace")
        passed, failed, skipped = totals(output, QML_TOTAL if suite.level in ("qml", "browser") else RUST_TOTAL)
        if status == "passed" and passed + failed == 0:
            status, reason = "failed", "no selected tests executed"
        if status == "passed" and suite.level == "browser" and skipped:
            status, reason = "failed", "browser tests unexpectedly skipped"
        elapsed = round(time.monotonic() - start, 2)
        lines = [f"{name}: {status} ({passed} passed, {failed} failed, {skipped} skipped; {elapsed:.2f}s)"]
        if reason:
            lines.append(f"  {reason}")
        if self.verbose:
            lines.append(output)
        elif status != "passed":
            for failure in failures:
                lines += [failure["excerpt"], "  command: " + shlex.join(failure["command"])]
            if not failures:
                lines.append("\n".join(output.splitlines()[-24:]))
            lines.append(f"  log: {path.relative_to(ROOT)}")
        return {"suite": name, "status": status, "passed": passed, "failed": failed,
                "skipped": skipped, "seconds": elapsed, "output_bytes": path.stat().st_size,
                "reason": reason, "commands": commands, "failures": failures,
                "live_provider_calls": None if suite.level in ("live", "live-db") else 0,
                "live_provider_tokens": None if suite.level in ("live", "live-db") else 0,
                "log": str(path.relative_to(ROOT))}, "\n".join(lines)


def main():
    os.chdir(ROOT)
    os.umask(0o077)
    # A timed-out caller sends SIGTERM; clean up servers and apps as Ctrl-C does.
    signal.signal(signal.SIGTERM, signal.default_int_handler)
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=("list", "quick", "focused", "changed", "full"))
    parser.add_argument("--suites", default="")
    parser.add_argument("--exclude", default="")
    parser.add_argument("--base", default="HEAD")
    parser.add_argument("--verbose", action="store_true")
    parser.add_argument("--jobs", type=int, default=os.environ.get("JOBS") or "4")
    args = parser.parse_args()
    if args.jobs < 1:
        parser.error("--jobs must be at least 1")
    if args.mode == "list":
        for name, suite in SUITES.items():
            print(f"{name:17} {suite.requirement}; {', '.join(suite.selectors) or 'all'}")
        print("Groups:", ", ".join(GROUPS))
        print("Database suites run JOBS at a time (default 4); live suites and scale run alone.")
        return 0
    reasons = {}
    try:
        if args.mode == "changed":
            selected, reasons = changed_suites(args.base)
        elif args.mode == "focused":
            selected = expand(args.suites)
        else:
            selected = expand(args.mode)
        excluded = set(expand(args.exclude))
        selected = [name for name in selected if name not in excluded]
        covered = {name for name in selected if ("core" in selected and name != "core" and SUITES[name].level == "core")
                   or ("rust-desktop" in selected and name != "rust-desktop" and SUITES[name].level == "rust")}
        selected = [name for name in selected if name not in covered]
        if not selected:
            raise ValueError("selection contains no suites")
    except (ValueError, subprocess.CalledProcessError) as error:
        parser.error(str(error))
    runner = Run(args.verbose, excluded)
    omitted = {name: "explicitly excluded" if name in excluded else "covered by selected Rust aggregate" if name in covered else "outside selection" for name in SUITES if name not in selected}
    print(f"{args.mode}: {', '.join(selected)}; {len(omitted)} other suites omitted", flush=True)
    if excluded:
        print("Excluded:", ", ".join(sorted(excluded)), flush=True)
    results = []
    try:
        for names, parallel in phases(selected):
            if parallel:
                done = runner.run_phase(names, args.jobs)
                results += [result for result, _ in done]
                for _, text in done:
                    print(text, flush=True)
            else:
                for name in names:
                    result, text = runner.run_phase([name], 1)[0]
                    results.append(result)
                    print(text, flush=True)
            # Native suites share one phase. Later ones measure time, so free the machine.
            runner.close()
    finally:
        runner.close()
    report = runner.directory / "report.json"
    report.write_text(json.dumps({"mode": args.mode, "selected": selected, "omitted": omitted,
                                  "selection_reasons": reasons, "results": results,
                                  "cleanup_errors": runner.cleanup_errors}, indent=2) + "\n")
    print(f"Report: {report.relative_to(ROOT)}")
    return int(bool(runner.cleanup_errors) or any(result["status"] != "passed" for result in results))


if __name__ == "__main__":
    sys.exit(main())
