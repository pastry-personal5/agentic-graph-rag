# P1-M32 — AI Connectors and Settings Polish Architecture

Status: Done

How the alt-ai v5.1.0 upgrade, the type changes, the oMLX sheet, and the shared oMLX key reach the core, the desktop, and QML. Decisions are in the [overview](milestone-32-ai-connectors-and-settings-polish-overview.md#owner-decisions).

## Approaches

- **Removing saved Qwen rows.** The owner chose a database upgrade step over skipping unknown types on load. A version-2 migration deletes them once and is easy to test. Skipping on load would leave the rows on disk until the next save and would need a filter on every load. After the upgrade, an older build reads the database as newer and refuses to save, as P1-M31 intends.
- **oMLX sheet.** The owner chose a separate `OmlxSettingsSheet.qml` over sharing the Ollama sheet. A change to oMLX then can't break Ollama, and the cost is two similar files.

## Dependency

- `Cargo.toml` pins alt-ai with `rev = "251ea0d8551ee7bbe5a25e89e15f28c29e59a454"`, the `v5.1.0` tag's commit, with the tag in a comment. The v5.1.0 notes report no source-breaking changes, and their oMLX scope matches this plan: one still image per one-shot request, only on oMLX 0.8.5 with `Qwen4-35B-A3B-oQ6e-mtp`.
- `tokio` gains the `rt-multi-thread` feature for the Settings worker, which the owner approved on 2026-12-17. See [Desktop](#desktop).

## Core (`crates/agentic-graph-rag-core/src/ai.rs`)

- `Kind::ALL` becomes `[Codex, ClaudeCode, Ollama, Omlx]`. Delete `Kind::QwenAcp` and `GrantPolicy::Required`, which only Qwen used, along with the code that only they reach. That includes `Kind::requires()`, so `candidate` checks only the grants each task needs.
- Labels: `Codex App Server - Remote`, `Claude Code print mode - Remote`, `Ollama native chat - Local`, `oMLX Chat Completions - Local`. The codes stay. oMLX's code is `omlx`.
- `Kind::Omlx` spec: `endpoint: Some("http://127.0.0.1:8196")`, `home_hint: None`, `pinned_model: None`, `grants: GrantPolicy::None`, and `schema: false`, because v5.1.0 refuses schema requests on oMLX.
- `omlx_endpoint(host, port)` follows `ollama_endpoint` but accepts only a literal loopback IP address, because alt-ai's `OmlxConfig::endpoint` requires one. Reject `localhost` with its own error code, `host_not_ip`. It uses the same `host_empty`, `host_not_local`, and `port_invalid` codes. `endpoint_parts` is reused.
- `Kind::has_endpoint()` marks the types whose rows have a host, a port, and thinking. `Preferences::from_value` accepts thinking on any such row, so a saved oMLX row with thinking on loads.
- `Preferences::put_backend` already starts a new revision when the endpoint or thinking changes. It needs no change.

## Preferences (`src/ai_backends.rs`)

Add a second migration script to `MIGRATIONS`. Never edit the first one.

```sql
UPDATE assignments SET backend = NULL, model = NULL
    WHERE backend IN (SELECT id FROM backends WHERE type = 'qwen_acp');
DELETE FROM backends WHERE type = 'qwen_acp';
```

Each task keeps its effort. Positions can leave gaps, because rows are read in `position` order.

## Desktop

- `Host` gains `config`, the path of `global_config.yaml`, and `settings_controller::connect(directory, config)` receives it from `main.rs`.
- `Host::client()` builds the app's one alt-ai client with `Client::with_credentials` and a `Keys` resolver. Settings and the desktop tests use it in place of `Client::new()`.
- `omlx_key(environment, config)` returns `OMLX_API_KEY` if it is set and not blank, otherwise `config.ai_backend.omlx.api_key`, otherwise nothing. It takes the environment value as an argument so a test can check the order without changing the process environment.
- `Host::profile` resolves `Kind::Omlx` to `ConnectorConfig::Omlx` with the row's endpoint. alt-ai v5.1.0 has no "no credential" result: a reference that doesn't resolve fails the request. So the profile sets `credential: Some(CredentialRef("omlx"))` only when `omlx_key` finds a key, and `None` otherwise, which sends no key. The profile is built for each request, and the resolver reads the key again when alt-ai sends it. alt-ai keys its admission scope on the whole config, so a key added mid-session gets a new scope rather than a mismatch.
- `options` builds `ProviderOptions::Omlx` with `enable_thinking: Some(row.think)`. `OmlxOptions` has no token limit, so Test Backend's larger limit for thinking applies only to Ollama. The Qwen branch is removed.
- `local_library/settings.rs` gains `omlx_api_key(path) -> Option<String>`. The desktop adapter wraps the result in alt-ai's `Secret`, so `local_library` doesn't depend on alt-ai. It reads the file through `private_bytes`, the same owner-only check the Neo4j settings use, and shares the YAML parser with `configured()`. A missing file or section, a file that other accounts can open, one that can't be parsed, and a blank or non-string key all give `None`, and no key text reaches logs. `configured()` ignores the new section. `config/global_config.example.yaml` shows the entry, commented out.
- `SettingsController::setOmlx(id, host, port, think)` and `setOllama` share `set_endpoint`, each with its own endpoint check. The backend view already sends `host`, `port`, and `think` for every row.
- The Settings worker's Tokio runtime has one worker thread instead of being a single-thread runtime. A single-thread runtime ran only during each job, so it never noticed when Ollama or oMLX closed an idle pooled HTTP connection. The next request reused the dead connection and failed with `TransportFailed`, so every second **Test Backend** failed. The live check found this. See the [evidence](milestone-32-ai-connectors-and-settings-polish-overview.md#acceptance-evidence).

## QML

- `SettingsBackends.qml`: the Type header, now named `typeHeader`, and `typeBox` go from `Layout.preferredWidth: 150` to `300`. **Profile Home** fills what is left. The **More** button appears on Ollama and oMLX rows, and its **Settings…** item, now `backendSettingsItem`, opens the sheet for the row's type.
- `OmlxSettingsSheet.qml`: a copy of `OllamaSettingsSheet.qml` with its own object names, the defaults from `root.typeInfo("omlx")`, `setOmlx`, and messages that don't suggest `localhost`, including one for `host_not_ip`. `build.rs` lists it.
- `SettingsPermissions.qml`: remove the Qwen warning and the required-grants path.
- `tests/StubSettings.qml` and `tests/tst_Settings.qml`: replace the Qwen fixtures with oMLX ones.

## Docs

Update `product-behavior.md` (type list and call-limit rule), `ux-settings-information-architecture.md`, `user-guide.md`, `software-architecture.md`, the P1-M13 overview and architecture, `phase-1.md`, `changelog.md`, and `docs/README.md`. Completed milestone docs keep their historical names.

## Sequencing

1. Pin v5.1.0, build, and run the tests with no behavior change.
2. Core: types, labels, Qwen removal, oMLX spec and endpoint check.
3. Preferences migration and its test.
4. Desktop: oMLX config, options, credential resolver, config reader, `setOmlx`.
5. QML: width, oMLX sheet, Permissions cleanup, tests.
6. Docs, live check, Peekaboo verification.
