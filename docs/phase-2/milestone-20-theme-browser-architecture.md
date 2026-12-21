# P2-M20 — Theme Browser Architecture

Status: Planned

Outline the shared-theme retrieval boundary deferred from P1-M18. Refine this design after the [owner interview for Theme Browser](milestone-20-theme-browser-overview.md#scope-and-open-choices).

- Read current titles, descriptions, and effective theme or other relevant claims through the existing library queries. Reuse canonical IDs and account membership. Use P1-M15 findings and P1-M20 owner corrections as evidence for the groupings. Define vocabulary normalization and aggregation during planning.
- Use the P1-M18 read-only photo similarity interface for additional tentative candidates when appropriate. Keep theme membership evidence explicit. Apply account and other confirmed filters before truncation. Keep videos with relevant saved text or findings eligible independently of photo similarity.
- Recompute results from the current visible-library revision. Bind paged results to their query, account scope and library session. Invalidate cached groupings when their supporting descriptions, claims, corrections, media or account membership change. Use bounded queries and reuse the existing private preview and details components.
- Choose grouping, ranking and navigation behavior with the owner. Include distinct loading, no-theme, partial-coverage and failure states, and verify the native view with synthetic data.
