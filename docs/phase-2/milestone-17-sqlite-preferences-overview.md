# P2-M17 — SQLite Preferences Overview

Status: Done

Store Settings preferences in a private SQLite database with ordered schema migrations. [P1-M12](../archive/phase-1/milestone-12-settings-and-ai-backends-overview.md) saved preferences as `preferences.json`. The owner chose to start fresh. The app starts from defaults and deletes the old file.

Plan: [Architecture](milestone-17-sqlite-preferences-architecture.md)

Continued from [P1-M31](../archive/phase-1/phase-1.md#p1-m31--sqlite-preferences).

## Scope

- Add the [owner-approved](../product-behavior.md#owner-approved-constraints) `rusqlite` dependency with its bundled SQLite.
- Save the call limit, backend rows, and task assignments in `preferences.sqlite3`, in the private settings folder.
- Use `PRAGMA user_version` as the only schema version. Apply migrations in order, each in a transaction. Never write a database whose version is newer than the app knows.
- Delete a leftover `preferences.json` in the settings folder. Remove the JSON load and save code, its `schema` field, and the P1-M30 fallback for a missing thinking field.
- Keep validation in the core crate, so a database row that breaks a rule loads as unreadable.
- Keep the Settings window, its messages, and `settings_controller.rs` behavior the same. After the change, Settings starts from defaults once.

Out of scope: backward compatibility with `preferences.json`, `library-state.json`, `config/global_config.yaml`, the Neo4j schema, encryption, and storing job state in SQLite.

## Owner decisions

Recorded on 2026-12-17.

- Drop compatibility with `preferences.json`. The app deletes a leftover file when it loads preferences and starts from defaults.
- On the next valid save, [delete an unreadable database](milestone-17-sqlite-preferences-architecture.md#unreadable-database) and its journal, then create a new one.
- A database that cannot be opened for a passing reason, such as a lock held by another copy of the app past the busy timeout or an I/O error, loads as busy, not unreadable. Settings shows defaults with a message and refuses saves until it is opened again, so a passing failure never deletes saved preferences.
- Use bundled SQLite, one table per entity, the file name `preferences.sqlite3`, and a rollback journal.
- Deliver the preferences store before P1-M13 starts using its call limit. The store was implemented in Phase 1, and the remaining native acceptance check carries forward to P2-M17.
- Keep `library-state.json` as it is. Only preferences move to SQLite.

## Completion checklist

- [x] `agr-ai` declares `rusqlite` with only the `bundled` feature, `agr-domain` has no SQLite dependency, and `Cargo.lock` includes `rusqlite`.
- [x] Preference-store tests cover first launch, a round trip of every field, a failed save that rolls back and leaves the earlier preferences, an unreadable database, a database that breaks a core rule, and a newer `user_version` whose file bytes stay unchanged after load and save.
- [x] A test shows that loading deletes a leftover `preferences.json` and still starts from defaults, and that a missing file is not an error.
- [x] A migration test with a two-step list upgrades a version 1 database to version 2, runs each step once and in order, and keeps the saved rows.
- [x] A test shows that the database file is created owner-only (`0600`).
- [x] A test shows that a valid save after an unreadable load deletes the bad database and its journal and creates a new one.
- [x] A test shows that a database locked past the busy timeout loads as busy, refuses saves, and keeps its bytes.
- [x] No code reads or writes `preferences.json`, and the core has no `from_json`, `to_json`, or `PREFERENCES_VERSION` for preferences.
- [x] On the target Mac, run the app with `AGENTIC_GRAPH_RAG_LIBRARY_SETTINGS` set to a scratch folder that holds a `preferences.json`. Settings opens with defaults, the JSON file is gone, and a change survives a restart.
- [x] Run the [required validation](../contribution-guide.md#required-validation) and update the architecture docs that name `preferences.json`.

## Acceptance evidence

- On 2026-12-21, the native app ran on Apple silicon with macOS 27.2.1 and a scratch settings directory. The legacy JSON specified a call limit of 3. Settings → AI Task displayed the factory default of 10,000, and the app removed the JSON file. Changing the limit to 100,007 created `preferences.sqlite3` with mode `0600`. A read-only query confirmed schema version 5 and the saved value. After quitting and relaunching the app against the same directory, Settings displayed 100,007.
- `cargo build --bin agentic-graph-rag`, all seven preference tests from `cargo test -p agr-ai preferences`, and `make check` passed. The local suite report is `target/test-runs/run-jo4myfih/report.json`. Neo4j and live provider suites were outside the scope of this Settings check.
