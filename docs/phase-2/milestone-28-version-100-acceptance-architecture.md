# P2-M28 — Version 1.0.0 Acceptance Architecture

Status: Planned

Qualify the delivered workflow through the macOS app and existing validation entry points. Use isolated fixtures for destructive and recovery cases and owner-approved inputs for live checks. [Completion checklist](milestone-28-version-100-acceptance-overview.md)

## Run order

1. Verify the release candidate, tool and service versions, and recorded P2-M27 fixture, baseline, and restore evidence. Run the applicable [automated and disposable integration suites](../contribution-guide.md#required-validation) before the owner run.
2. Resolve outstanding short native and deferred keyboard and accessibility checks with representative fixture data. Exercise account changes, missing evidence, and availability changes under the [trust boundaries](../software-architecture.md#trust-boundaries).
3. Run the owner-approved end-to-end workflow and target-size live cases after synthetic qualification passes. Capture the app's visible results, latency, and workflow outcomes for comparison with the baseline. Keep private media, export paths, and account data on the owner's Mac.
4. Record commands, suite reports, native evidence, and open checks. Keep the owner-approved live Ollama exemption and other existing scope decisions in effect. Resolve the deferred signing and packaging decision with the owner if distributing outside Cargo. [Deferred owner decisions](../product-behavior.md#deferred-owner-decisions)
