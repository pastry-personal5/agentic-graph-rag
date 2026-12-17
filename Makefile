.DEFAULT_GOAL := help

CARGO ?= cargo

.PHONY: help run run-trace dev-run-mac dev-run-trace-mac rel-run-mac dev-build rel-build fmt fmt-check lint test check clean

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
		'check' 'Check formatting, run Clippy, and run tests' \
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

check: fmt-check lint test

clean:
	@$(CARGO) clean --quiet
