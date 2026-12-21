# P1-M32 — AI Connectors and Settings Polish Overview

Status: Done

Move to alt-ai v5.1.0 and its connector names, add an oMLX backend type, drop Qwen Code, and widen the **Type** selector in **Settings → AI backends**. alt-ai v5.1.0 was tagged at `251ea0d` before implementation started.

## Owner decisions

Recorded on 2026-12-17.

- Wait for alt-ai **v5.1.0** before any implementation, and pin it directly. The owner expects v5.1.0 to admit image input on oMLX. On 2026-12-17 the remote's newest tag was `v5.0.0` (`5e47cba`), with no v5.1.0 tag, branch, or plan.
- The **Type** selector shows these labels, in this order: **Codex App Server - Remote**, **Claude Code print mode - Remote**, **Ollama native chat - Local**, **oMLX Chat Completions - Local**. The names come from alt-ai's [canonical connector names](https://github.com/pastry-personal5/alt-ai/blob/main/docs/connector-names.md). The suffix keeps the call-limit cue: Remote types consume units, Local types don't.
- The **Type** selector and its column header are twice as wide, 300 pixels instead of 150.
- Drop **Qwen Code ACP**. Don't add **Qwen Code headless**. Remove saved Qwen Code ACP backends without notice and leave their tasks with no backend. The database upgrade does this once.
- An oMLX row's **More → Settings…** sheet has the same fields and rules as the Ollama sheet: **Host** on this Mac, **Port**, and **Allow thinking**. It is a separate sheet, not a shared one. The factory default port is `8196`.
- All oMLX backends share one API key. `OMLX_API_KEY` wins over `config.ai_backend.omlx.api_key` in `config/global_config.yaml`. With neither set, requests carry no key. The key never appears in Settings or in the preferences database.
- Calls to oMLX consume no call-limit units, like Ollama.
- Run P1-M32 after P1-M31 and before P1-M13.

## Scope

- Pin alt-ai v5.1.0 and keep the build and tests passing.
- Relabel the remaining types. Stored type codes stay `codex`, `claude_code`, and `ollama`, so saved rows keep their type.
- Remove Qwen Code ACP from the type table, the backend resolution, the Permissions card, and its warning.
- Add the oMLX type: new rows use `http://127.0.0.1:8196` with thinking off. It lists its models like Ollama and has no permissions. The tasks it supports come from alt-ai's support report.
- Add the oMLX settings sheet and its **More** menu.
- Read the shared oMLX API key at request time. `config/global_config.example.yaml` documents the optional `config.ai_backend.omlx.api_key` entry.
- Update the product, UX, user guide, and architecture docs, the P1-M13 plans that name Qwen Code ACP, and the call-limit rule.

Out of scope: Qwen Code headless, a key field in Settings, per-backend keys, oMLX hosts on other machines, and converting images that alt-ai rejects.

## Completion checklist

- [x] alt-ai v5.1.0 is tagged on the remote, and `Cargo.toml` pins it by tag and commit.
- [x] Core tests show the four types in order with the new labels, `Kind::parse("qwen_acp")` returning `None`, and oMLX defaults of `http://127.0.0.1:8196`, thinking off, no grants, and a listed model.
- [x] A core test checks the oMLX sheet's rules: loopback IP addresses are accepted, `localhost`, an empty host, and a host on another machine are rejected, and so are ports outside 1 to 65535.
- [x] A preferences test opens a version-1 database that has a Qwen Code ACP row with assigned tasks. After the upgrade the row is gone, those tasks have no backend or model, and the other rows and assignments are unchanged.
- [x] Desktop tests show that oMLX rows resolve to `ConnectorConfig::Omlx` with the row's endpoint, that thinking reaches the oMLX request options, and that the key comes from `OMLX_API_KEY` first, then the config file, then is left out.
- [x] A config test reads `config.ai_backend.omlx.api_key`. A config file without that section still loads the Neo4j settings.
- [x] `tst_Settings.qml` covers the 300-pixel Type selector and header, the four labels, no Qwen warning in Permissions, the **More** button on oMLX and Ollama rows only, and the oMLX sheet's defaults, Save, error, Restore Defaults, and Cancel.
- [x] On the target Mac, with a scratch settings folder, add an oMLX row, list its models, and see **Test Backend** answer with the key from the config file. Unset the key and see the failure reported. Check the photo tasks' support against what v5.1.0 qualifies.
- [x] Peekaboo screenshots of **Settings → AI backends** show the wider selector, all four labels without truncation, and the oMLX sheet.
- [x] Run the [required validation](../../contribution-guide.md#required-validation) and update the docs listed in the scope.

## Acceptance evidence

Recorded on 2026-12-17.

- **Dependency.** `Cargo.toml` pins alt-ai by `rev = "251ea0d8551ee7bbe5a25e89e15f28c29e59a454"`, the `v5.1.0` tag, with the tag in a comment. The v5.1.0 notes report no source-breaking changes and only admit oMLX image input, which matches this plan. With the new pin and no other change, `cargo test` passed 135 tests.
- **Automated.** `make check` passed with 139 Rust tests and 28 ignored.
  - `describes_every_type_once` checks the four labels in order, `Kind::parse("qwen_acp")` returning `None`, and the oMLX defaults. `accepts_only_loopback_ip_addresses_for_omlx` covers the sheet's host and port rules. `validates_stored_preferences` loads an oMLX row with thinking on.
  - `removes_qwen_rows_once_and_keeps_the_rest` upgrades a version-1 database with a Qwen Code ACP row and an assignment with an effort. The row is gone, the task keeps its effort with no backend or model, and the other rows and assignments are unchanged.
  - `omlx_rows_use_their_endpoint_and_the_shared_key` and `local_requests_carry_the_rows_thinking` cover the oMLX profile, the key order, and `enable_thinking`. `reads_the_omlx_key_from_an_owner_only_config_file` covers the config reader, including a file with that section that still loads the Neo4j settings.
- **Qt Quick.** `tst_Settings.qml` passed all 12 tests, including `test_showsTheFourTypesInAWideSelector`, `test_editsOmlxSettingsFromTheMoreMenu`, and `test_localTypesHaveNoPermissions`. The offscreen suite passed 78 tests with 17 skipped. `make dev-build` and `qmllint` were clean.
- **Live check.** The app ran from `target/debug` with `AGENTIC_GRAPH_RAG_LIBRARY_SETTINGS` set to a scratch folder. Its `global_config.yaml` held only the oMLX key copied from the owner's config, and `OMLX_API_KEY` was unset. `omlx --version` reported `0.8.5`, and the server on `127.0.0.1:8196` answers 401 without a key. The scratch folder, with its copy of the key, was deleted after the check. Peekaboo used foreground input.
  - A new row set to **oMLX Chat Completions - Local** and named `mlx` listed `Qwen4-35B-A3B-oQ6e-mtp`. With that model, **Generate photo title** and **Generate photo description** both showed supported, which matches v5.1.0's qualified oMLX image route: one PNG with that model on oMLX 0.8.5.
  - **Fix found live.** **Test Backend** alternated between "could not be reached" and an answer. The settings worker's single-thread Tokio runtime ran only during each job, so a pooled HTTP connection that the server closed while idle was reused and failed with `TransportFailed`. A standalone alt-ai program reproduced the pattern and passed once its runtime kept one worker thread. The worker now does the same. After a rebuild, three tests 20 seconds apart all answered. Ollama rows use the same worker and should behave the same way, but this was not checked live.
  - The open **Type** list showed all four labels in full in the 300-pixel selector. **More → Settings…** opened "Settings for mlx" with `127.0.0.1`, `8196`, and **Allow thinking** off. Saving `localhost` showed "Enter an IP address such as 127.0.0.1, not a name such as localhost."
  - With the key removed from the scratch config, the row showed that the backend did not list its models, and **Test Backend** reported that the backend is not signed in.

## Deviations from the plan

The [architecture](milestone-32-ai-connectors-and-settings-polish-architecture.md) now describes what was built. These points differ from the plan the owner approved, and the owner accepted them on 2026-12-17.

- `omlx_api_key` returns `Option<String>`, and the desktop adapter wraps it in alt-ai's `Secret`.
- A row sends a credential reference only when a key is found, because alt-ai v5.1.0 fails a reference that doesn't resolve.
- `OmlxOptions` has no token limit, so Test Backend's larger thinking limit doesn't apply to oMLX.
- `Kind::requires()` was deleted along with `GrantPolicy::Required`.
- The Settings worker's Tokio runtime uses one worker thread, which needs `tokio`'s `rt-multi-thread` feature. The owner approved that feature on 2026-12-17.
