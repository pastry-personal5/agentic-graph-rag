# P2-M17 — SQLite Preferences Architecture

Status: Done

Settings uses a private SQLite database through `agr_ai::preferences::load` and `agr_ai::preferences::save`. The app deletes the `preferences.json` store from [P1-M12](../phase-1/milestone-12-settings-and-ai-backends-architecture.md) and begins with default values. [Overview](milestone-17-sqlite-preferences-overview.md)

## Dependency

The [`agr-ai` crate](../../../crates/ai/Cargo.toml) declares the bundled SQLite dependency.

```toml
rusqlite = { version = "0.44", default-features = false, features = ["bundled"] }
```

- `bundled` compiles a fixed SQLite release into the app with the existing C toolchain, so behavior does not depend on the macOS system library. The defaults are off because the app needs neither the statement cache nor the WebAssembly build.
- `rusqlite` and `libsqlite3-sys` are MIT-licensed and SQLite is in the public domain, all compatible with Apache-2.0. The owner approved the dependency on 2026-12-17.
- The core crate stays free of SQLite, as it stays free of alt-ai.

## Schema versioning

`PRAGMA user_version` is the only version of the preferences.

| `user_version` | Meaning | `load` | `save` |
|---|---|---|---|
| No database file, or 0 | No schema yet, including a first save that stopped before commit. | Defaults, `FileState::Ready`. | Run every migration, then write. |
| 1 to `MIGRATIONS.len()` | Written by this app or an older one. | Run pending migrations, then read. | Run pending migrations, then write. |
| Above `MIGRATIONS.len()` | Written by a newer app. | `FileState::Newer`, defaults shown, no migration. | Refused before changing the schema or rows. |

- `MIGRATIONS: &[&str]` lists one SQL script per version. Version *n* is `MIGRATIONS[n - 1]`. Scripts are never edited after release. A change adds a script.
- The caller starts an `IMMEDIATE` transaction. `migrate` reads `user_version`, runs the missing scripts in order and sets `user_version` to the list length. The caller commits after it has read or saved the preferences. With no missing script, the migration writes nothing. A failure rolls back to the earlier version. Tests pass their own two-step list.
- A migration whose data must pass the core rules runs in Rust within the same transaction. Version 1 needs none.

### Version 1

```sql
CREATE TABLE settings (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    call_limit INTEGER NOT NULL
) STRICT;
CREATE TABLE backends (
    position INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    alias TEXT NOT NULL,
    type TEXT NOT NULL,
    revision INTEGER NOT NULL,
    profile_home TEXT NOT NULL,
    endpoint TEXT NOT NULL,
    think INTEGER NOT NULL CHECK (think IN (0, 1)),
    read_files INTEGER NOT NULL CHECK (read_files IN (0, 1)),
    run_commands INTEGER NOT NULL CHECK (run_commands IN (0, 1))
) STRICT;
CREATE TABLE assignments (
    task TEXT PRIMARY KEY,
    backend TEXT,
    model TEXT,
    effort TEXT
) STRICT;
```

- `position` keeps the order of the Settings rows. Codes are the stored codes that `Kind::parse`, `Task::parse`, and `Effort::parse` already read.
- The tables check only types. Alias rules, grants per type, thinking only for Ollama - Local, and the call limit range stay in the core.

### Versions 2–6

The [current migration list](../../../crates/ai/src/preferences.rs) removes Qwen Code ACP backends and clears their backend and model assignments in version 2, adds throttling in version 3, merges title task rows into the corresponding description tasks in version 4, adds the capture-place lookup preference in version 5, and adds the ordered recent Takeout folder table in version 6. [P2-M4](../../phase-2/milestone-04-import-setup-polish-architecture.md#recent-folders)

## Core

- Remove `PREFERENCES_VERSION`, `Preferences::to_json`, and `Preferences::from_json`, and the `LoadError::Newer` case that only the JSON `schema` field produced. The desktop store decides `Newer` from `user_version`.
- Make the private `Preferences::parse` public as `Preferences::from_value(&Value) -> Option<Self>`, the single validator for loaded preferences. Make `think` required, dropping the P1-M30 fallback for rows without it.
- Port the core round-trip tests to build the `Value` directly.

## Desktop store

[`crates/ai/src/preferences.rs`](../../../crates/ai/src/preferences.rs) exposes `load(directory) -> (Preferences, FileState)` and `save(directory, &Preferences, FileState) -> Result<(), ()>`. Each call opens its own connection when it needs the database, so workers can read preferences from another thread.

- **Old file.** `load` deletes `preferences.json` in the directory if it exists, as the owner approved on 2026-12-17. A missing file is not an error. A failed delete is ignored, since nothing reads the file.
- **Open.** Create the directory with `private_directory`. If `preferences.sqlite3` does not exist, create it with `OpenOptions::create_new` and mode `0600` before `Connection::open`, so SQLite never creates it with the process umask. SQLite gives its journal the database file's mode. Set `busy_timeout` to five seconds, `journal_mode = DELETE`, `synchronous = FULL`, and `fullfsync = ON`, which matches the `F_FULLFSYNC` that `write_private` got from `sync_all`.
- **Load.** No file or `user_version` 0: defaults. Otherwise migrate if needed, read the three tables into a `Value` with the core's field names, and validate it through `from_value`. An error about the file's contents (`SQLITE_CORRUPT`, `SQLITE_NOTADB`, `SQLITE_ERROR` such as a missing table, a constraint, type or size error, a value that fails conversion) or a failed rule returns defaults with `FileState::Unreadable`. Any other SQLite error may pass, such as a lock still held after the busy timeout, an I/O error or a full disk. It returns defaults with `FileState::Busy`.
- **Save.** Refuse `FileState::Newer` and `FileState::Busy`, so a lock or a passing I/O error never turns into a deleted database. Settings shows `busy` until it is opened again. In one `IMMEDIATE` transaction, run pending migrations, delete every row, and insert the settings row, the backends in order, and the assignments. A failure rolls back and returns `Err(())`, so the controller shows `save_failed` and the earlier preferences stay.
- **Two instances.** SQLite's lock serializes the writes, and the last save wins, as before.
- Update the doc comments in `ai_backends.rs` and `settings_controller.rs` that name `preferences.json`.

### Unreadable database

As the [owner decided](milestone-17-sqlite-preferences-overview.md#owner-decisions), if the database was unreadable at load, the next valid save deletes `preferences.sqlite3` and any `preferences.sqlite3-journal`, then creates a new database. The journal must go too: SQLite would otherwise roll a leftover journal back into the new file. A newer database is never deleted, and neither is one that the save cannot open for a reason other than its contents.

## Delivery

Phase 1 implemented the SQLite store and moved it into `agr-ai` during [P1-M37](../phase-1/milestone-37-refactoring-architecture.md). Phase 2 verified the Settings workflow on the target Mac. [Acceptance evidence](milestone-17-sqlite-preferences-overview.md#acceptance-evidence)
