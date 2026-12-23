# P2-M28 — Version 2.0.0 Acceptance

Status: Planned

Verify the complete v2.0.0 workflow and close the deferred acceptance checks on the owner's Mac. Use the measured scale and isolated restore evidence from P2-M27 as the baseline.

[Architecture](milestone-28-version-200-acceptance-architecture.md) · [Phase 2](phase-2.md#p2-m28--version-200-acceptance) · [Original P1-M64 entry](../archive/phase-1/phase-1.md#p1-m64--version-100-acceptance)

## Completion checklist

- [ ] Confirm prior milestones' evidence, the representative scale run, and the isolated restore. Resolve remaining release blockers and record any owner-approved scope decisions.
- [ ] Run the [v2.0.0 workflow](../product-behavior.md#intended-capabilities) with the owner, including account-bound import and update through Browse, Analyze, corrections, Review, and cited Ask answers. Verify the [GUI checks](../ux-gui.md#gui-acceptance-checks), [Graph GUI checks](../ux-graph-gui.md#graph-gui-acceptance-checks), and [trust boundaries](../software-architecture.md#trust-boundaries).
- [ ] Run the deferred `test_jobControlsNameTheirAccount` and `disposable_neo4j_imports_a_private_export` checks with their required fixtures. Retire the acceptance-specific skips once the cases can run as intended. The old skip reasons refer to P1-M64.
- [ ] Verify accessible names, roles, and values, contrast, larger text, and macOS appearance, Increase Contrast, Reduce Transparency and Reduce Motion on every screen in scope. Run automated and live keyboard navigation checks under the [owner-approved scope and exemptions](../contribution-guide.md#test-scope-by-milestone).
- [ ] Qualify full-size live photo indexing and similarity timing, graph exploration, Status responsiveness during processing, and Ask retrieval, evidence responsiveness, and sustained chat. Reconcile other explicitly deferred long-running live coverage in the milestone evidence.
- [ ] Complete the owner's [three-query Google Photos comparison](../archive/phase-1/milestone-17-photo-search-overview.md#google-photos-comparison) for **Wuliangye**, **Woman**, and **Tea**. The expected item can appear anywhere in the app's results.
- [ ] Resolve short live coverage where applicable, including regional Google sign-in, post-removal and GUI polish checks, Ask account switching, and Analyze failure diagnostics. Record passed cases and any blocked or owner-exempt coverage.
- [ ] Record the acceptance run, deviations, and measurements in this milestone. Hand the evidence and any approved exclusions to [P2-M64](milestone-64-release-v200-overview.md) for the v2.0.0 release notes.
