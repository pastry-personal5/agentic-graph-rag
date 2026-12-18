.DEFAULT_GOAL := help

CARGO ?= cargo
PYTHON ?= python3
BASE ?= HEAD
SUITES ?=
EXCLUDE ?=
JOBS ?= 4
VERBOSE ?=

.PHONY: help run run-trace dev-run-mac dev-run-trace-mac rel-run-mac dev-build rel-build fmt fmt-check lint test test-list test-quick test-focused test-changed test-automated test-full check-docs check-boundaries check clean

help:
	@printf '%-16s %s\n' \
		'Usage:' 'make <target>' \
		'help' 'Show this help' \
		'run' 'Alias for dev-run-mac' \
		'run-trace' 'Alias for dev-run-trace-mac' \
		'dev-run-mac' 'Build and run the macOS app in debug mode' \
		'dev-run-trace-mac' 'Build and run the macOS app with TRACE diagnostics' \
		'rel-run-mac' 'Build and run the macOS app in release mode' \
		'dev-build' 'Build in debug mode' \
		'rel-build' 'Build in release mode' \
		'fmt' 'Format Rust code' \
		'fmt-check' 'Check Rust formatting' \
		'lint' 'Run Clippy with warnings treated as errors' \
		'test' 'Run Rust tests' \
		'test-list' 'List selectable suites and prerequisites' \
		'test-quick' 'Run the independent Rust core' \
		'test-focused' 'Run SUITES (comma-separated); optional EXCLUDE, JOBS (default 4)' \
		'test-changed' 'Select tests from changed paths relative to BASE' \
		'test-automated' 'Run all non-service Rust and Qt Quick suites' \
		'test-full' 'Run automated and disposable Neo4j suites' \
		'check-docs' 'Check current documentation links and anchors' \
		'check-boundaries' 'Check the crate layers against Cargo metadata' \
		'check' 'Check formatting, run Clippy, and run automated tests' \
		'clean' 'Remove Cargo build artifacts'
	@printf '\n%s\n%s\n' \
		'AGENTIC_GRAPH_RAG_LOG_LEVEL accepts trace, debug, info, warn, or error.' \
		'Defaults to debug for dev-run-mac and info for rel-run-mac.'

run: dev-run-mac

run-trace: dev-run-trace-mac

dev-run-mac:
	@AGENTIC_GRAPH_RAG_LOG_LEVEL="$${AGENTIC_GRAPH_RAG_LOG_LEVEL-debug}" $(CARGO) run --quiet

dev-run-trace-mac:
	@AGENTIC_GRAPH_RAG_LOG_LEVEL=trace $(CARGO) run --quiet

rel-run-mac:
	@AGENTIC_GRAPH_RAG_LOG_LEVEL="$${AGENTIC_GRAPH_RAG_LOG_LEVEL-info}" $(CARGO) run --quiet --release

dev-build:
	@$(CARGO) build --quiet

rel-build:
	@$(CARGO) build --quiet --release

fmt:
	@$(CARGO) fmt --all

fmt-check:
	@$(CARGO) fmt --all -- --check

lint:
	@$(CARGO) clippy --quiet --all-targets -- -D warnings

test:
	@$(CARGO) test --quiet

test-list:
	@$(PYTHON) -B scripts/test_suites.py list

test-quick:
	@CARGO="$(CARGO)" $(PYTHON) -B scripts/test_suites.py quick --exclude "$(EXCLUDE)" --jobs "$(JOBS)" $(VERBOSE)

test-focused:
	@CARGO="$(CARGO)" $(PYTHON) -B scripts/test_suites.py focused --suites "$(SUITES)" --exclude "$(EXCLUDE)" --jobs "$(JOBS)" $(VERBOSE)

test-changed:
	@CARGO="$(CARGO)" $(PYTHON) -B scripts/test_suites.py changed --base "$(BASE)" --exclude "$(EXCLUDE)" --jobs "$(JOBS)" $(VERBOSE)

test-automated:
	@CARGO="$(CARGO)" $(PYTHON) -B scripts/test_suites.py focused --suites automated --exclude "$(EXCLUDE)" --jobs "$(JOBS)" $(VERBOSE)

test-full:
	@CARGO="$(CARGO)" $(PYTHON) -B scripts/test_suites.py full --exclude "$(EXCLUDE)" --jobs "$(JOBS)" $(VERBOSE)

check-docs:
	@$(PYTHON) -B scripts/check_docs.py

check-boundaries:
	@$(PYTHON) -B scripts/check_architecture_test.py -q
	@CARGO="$(CARGO)" $(PYTHON) -B scripts/check_architecture.py

check: fmt-check lint check-docs check-boundaries test-automated

clean:
	@$(CARGO) clean --quiet
