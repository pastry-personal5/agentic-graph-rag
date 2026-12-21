# P1-M30 — Ollama - Local Settings Overview

Status: Done

Let the owner change where an **Ollama - Local** backend connects and whether it may think, from its row in **Settings → AI backends**. [P1-M12](milestone-12-settings-and-ai-backends-overview.md) saved a fixed endpoint, `http://127.0.0.1:8186`, and always sent thinking off.

## Scope

- Add a **More** button (⋯) at the right end of each Ollama - Local row. Its menu has one item, **Settings…**, which opens a sheet for that row.
- The sheet edits **Host**, **Port**, and **Allow thinking**, and has **Restore Defaults**, **Cancel**, and **Save**. Defaults are `127.0.0.1`, `8186`, and thinking off.
- Accept only hosts on this Mac: `localhost` or a loopback IP address. The connection is plain HTTP, so a host on another machine would send photos and prompts unencrypted. Accept ports 1 to 65535. The core validates both, and the sheet shows the reason and stays open on an invalid entry.
- Saving a change to the endpoint or thinking starts a new backend revision, so the model list, task support, and the Test Backend result are checked again.
- Thinking reaches every Ollama request the app sends: model support, Test Backend, and the task profile that later dispatch uses.
- Existing `preferences.json` files stay readable. A row without the thinking field reads as thinking off.

Out of scope: a credential for a protected Ollama server, hosts on other machines, and per-task thinking.

## Completion checklist

- [x] Core tests accept `127.0.0.1`, `127.0.0.2`, `::1`, and `localhost`, reject an empty host, a host on another machine, ports 0 and 65536, and text that is not a number, and round-trip the host and port of an IPv4 and an IPv6 endpoint.
- [x] Core tests show that changing the endpoint or thinking increases the revision, and that a `preferences.json` row without the thinking field loads with thinking off.
- [x] A desktop test shows that thinking reaches the Ollama request options.
- [x] `tst_Settings.qml` covers the More button appearing only on Ollama - Local rows, the sheet's prefilled values, Save, an error that keeps the sheet open, Restore Defaults, and Cancel.
- [x] On the target Mac, change the port to an unused one and verify that **Test Backend** reports that the backend could not be reached. Restore Defaults, save, and verify that **Test Backend** answers. Turn on **Allow thinking** and verify that **Test Backend** still answers.
- [x] Run the [required validation](../../contribution-guide.md#required-validation) and update the user guide and Settings layout docs.

## Acceptance evidence so far

Recorded on 2026-12-17.

- **Automated.** `make check` passed with 131 Rust tests and 28 ignored. `accepts_only_ollama_endpoints_on_this_mac` covers the accepted and rejected hosts and ports and the round trip. `new_ollama_settings_start_a_new_revision` covers the revision and the resolved profile, and `stores_preferences_and_rejects_bad_files` loads a row without the thinking field. `ollama_requests_carry_the_rows_thinking` covers the request options. The offscreen Qt Quick suite passed 76 tests with 17 skipped, including `test_editsOllamaSettingsFromTheMoreMenu`. `make dev-build` and `qmllint` were clean.
- **Live check.** The app ran from `target/debug` with `AGENTIC_GRAPH_RAG_LIBRARY_SETTINGS` set to a scratch folder, so the owner's preferences were not touched. Background input did not open the Settings window, so Peekaboo used foreground input, which the owner approved for this check.
  - A new Ollama - Local row named `local` showed the ⋯ button with the tooltip **More**, and its menu showed **Settings…**. The sheet opened as "Settings for local" with `127.0.0.1`, `8186`, and **Allow thinking** off, and the host field had focus.
  - Saving the port `81868199` showed "Enter a port from 1 to 65535." and kept the sheet open. Port `8199` saved `http://127.0.0.1:8199` at revision 2, and the row showed that the backend did not list its models.
  - **Restore Defaults** filled `127.0.0.1` and `8186`, and saving it moved the row to revision 3 and listed `qwen3.6:35b-a3b`. With **Answer** assigned to that model, **Test Backend** reported that the backend answered and the task showed supported.
  - Port `8199` again (revision 4): **Test Backend** reported that the backend could not be reached, and the Answer row said its saved choices could not be checked.
  - **Restore Defaults** with **Allow thinking** on saved `http://127.0.0.1:8186` with `think: true` at revision 5. **Test Backend** reported that the backend answered.
  - **Fix found live.** The menu opened from the button's left edge and ran past the window's right edge. It now opens right-aligned to the button, and a rebuilt app showed it inside the window.
