# P1-M12 — Settings and AI Backends Architecture

Status: Planned

Use the existing Settings shell with a desktop controller backed by private preferences and Keychain storage. Keep task capability and permission rules in Rust so job workers can apply the same rules as Settings.

## Configuration and storage

- Define stable identities for the backend, model and mode, and typed capability descriptors for image input, structured output and tool access. Store one selected profile per task and the default call limit. Applying one backend updates all four selections in one save, then reports task eligibility individually. A missing or unqualified profile remains unavailable until resolved. [Backend capability research](../archive/research/p1-m1/ai-backends-and-web-research.md#r10-what-can-each-backend-actually-do)
- Keep preferences outside the Neo4j schema and independent of library selection. Reuse the owner-only, atomic save pattern in [library settings](../../src/local_library/settings.rs). Give provider credentials their own Keychain entries scoped to the backend and credential identity. Stage a replacement credential before updating its reference so a failed preference write leaves the saved profile usable. Return credential presence and sanitized errors to the UI. Keep secrets in the adapter apart from transient password entry.
- Store explicit permission by backend mode and require new authorization when its capability changes. Check current permission and credential availability again before dispatch, including for a profile already selected by a queued job. Changing the selection or permission never silently changes the provider receiving a task. Describe the effect of selecting a remote backend and of enabling a mode that can read files or run commands. [Trust boundaries](../software-architecture.md#trust-boundaries)

## Delivery

1. Implement the typed configuration and validation with a fake credential store, then wire private persistence and a new Keychain adapter. The earlier Neo4j adapter was removed on 2026-12-13. Verify persistence and interrupted replacement before wiring QML.
2. Extend [SettingsWindow.qml](../../qml/SettingsWindow.qml) in place. Put **Call limit** in General and related selectors in AI backends. Run credential I/O off the GUI thread and deliver saved state through CXX-Qt. Preserve category focus and show which changes need owner action. [Settings GUI](../ux-gui.md#settings)
3. Give [P1-M13](milestone-13-recoverable-ai-tasks-and-call-limits-architecture.md) a typed default, qualified profile identity and capability result. Settings changes update setup defaults and future selections. Job dispatch resolves its saved profile and rechecks permission before sending data.
