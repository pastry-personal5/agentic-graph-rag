# P1-M30 — Ollama - Local Settings Architecture

Status: Done

## Core

- `Backend` gains `think: bool`, used only by Ollama - Local, and `Profile` carries it so a task keeps the value it was resolved with.
- `ollama_endpoint(host, port)` checks the entry and builds the endpoint. It trims both fields and accepts `localhost` or any IP address whose `is_loopback()` is true. The port must parse as a `u16` other than 0. IPv6 hosts are bracketed, as in `http://[::1]:8186`. Errors are `host_empty`, `host_not_local`, and `port_invalid`. `endpoint_parts(endpoint)` returns the host and port for the sheet.
- `Preferences::put_backend` starts a new revision when the endpoint or thinking changes, as it already does for the type and profile home. The grants stay, because Ollama - Local has none.
- `preferences.json` stores `think` for each row. Parsing treats a missing `think` as `false`, so the schema version stays the same and older files stay readable.

## Desktop

- `ai_backends::options` takes the row's thinking flag instead of always sending `think: false`. Model support and Test Backend both pass it.
- Test Backend raises its token limit from 16 to 1,024 when thinking is on, because Ollama counts thinking tokens against the limit. The live check answered with thinking on at 1,024. The 16-token limit with thinking on was not tried.
- `SettingsController::setOllama(id, host, port, think)` validates through the core, saves the row through the existing edit path, and returns an error code, or an empty string on success. The backend view adds `host`, `port`, and `think` for Ollama - Local rows.

## QML

- `SettingsBackends.qml` adds a 36-pixel **More** button after **Remove Backend** on Ollama - Local rows and an equal spacer on other rows and in the header, so the columns stay aligned. The button opens a `Menu` with **Settings…**.
- `OllamaSettingsSheet.qml` is a modal `Dialog` in the style of the existing confirmation sheets. It shows **Host** and **Port** fields, an **Allow thinking** check box, the error under the field it concerns, and **Restore Defaults**, **Cancel**, and **Save**.
