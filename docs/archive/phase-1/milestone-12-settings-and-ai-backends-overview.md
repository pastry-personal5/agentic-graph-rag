# P1-M12 — Settings and AI Backends

Status: Done

Save the owner's AI backends, task assignments, backend permissions, and the default call limit. Give later jobs a typed configuration they can validate before dispatch.

## Scope

- Add the [backend table](../../ux-settings-information-architecture.md#ai-backends-layout) to **Settings → AI backends**. The **Add backend** button adds an editable row. Each row has a **Type** selector, an editable **Alias**, a **Profile Home** field for Codex and Qwen Code ACP, and a **Remove** button. Valid edits save immediately, without a Save button.
- Offer **Codex - Remote**, **Claude Code - Remote**, **Qwen Code ACP - Local**, and **Ollama - Local**. Describe each type in one table in the core crate, so a later type needs a table entry and its alt-ai connector, with no type checks elsewhere. Require an alias of 1 to 32 ASCII letters, digits, underscores, or hyphens that no other row uses, ignoring case. For Codex and Qwen Code ACP, let the owner type or paste a folder path or choose a folder in the native macOS folder picker.
- Use simple bitmap controls for **Add backend**, **Choose Folder…**, and **Remove backend**. Keep the add label visible and provide tooltips for the folder and minus buttons. Use a text button for **Apply backend to all tasks…**. [Settings GUI](../../ux-gui.md#settings)
- Add a [Task assignments card](../../ux-settings-information-architecture.md#ai-task-layout) with **Task**, **AI Backend**, **Model**, and **Reasoning Effort** columns. Assign a saved backend to each AI task category, including independent photo title and description tasks. Let the owner choose a model for each Codex or Ollama - Local assignment from the list that backend reports through alt-ai, and a reasoning effort when the model offers one. Show in each row whether alt-ai supports that task's request on the assigned backend, model, and effort, with alt-ai's reason when it does not. Retain the action to apply one backend to all tasks and show unavailable assignments beside the affected task.
- Add a **Test Backend** button to each saved backend row. It sends one short text prompt through alt-ai and shows whether the backend answered or why it failed. The owner added it on 2026-12-16 because a capability check cannot observe inference.
- Add a [Backend permissions card](../../ux-settings-information-architecture.md#backend-permissions-layout) with **Read files** and **Run commands** for each Codex, Claude Code, and Qwen Code ACP backend. Both start off and are explained next to the controls. Qwen Code decides its own tool use and alt-ai can't limit it, so its tasks wait until both are on, and the card says so. Ollama - Local has no file or command access.
- Populate **General** with the default **Call limit**: 10,000 on first launch, a whole number from 1 to 10,000,000. [AI processing](../../product-behavior.md#ai-processing)
- Verify the resolution path with a deterministic backend injected by Rust tests. It is not a fourth backend type. Dispatch and per-job accounting start in [P1-M13](milestone-13-recoverable-ai-tasks-and-call-limits-overview.md).

### Out of scope

- Stored provider secrets and a Keychain adapter. None of the four types needs one: Codex keeps its sign-in in its profile home, Claude Code uses its own sign-in, Qwen Code ACP uses its profile home's configuration, and Ollama - Local runs locally. The owner removed credentials from this milestone on 2026-12-16.
- Model selection for Claude Code and Qwen Code ACP. Their profiles pin the models alt-ai qualified. alt-ai can't list Qwen Code ACP models from a stock configuration, so the owner dropped listing on 2026-12-17.
- Enabling dispatch for any task. Each workflow milestone enables its tasks after testing its prompts and output on a supported backend.
- Web search providers and shortcut editing, which belong to [P1-M21](phase-1.md#p1-m21--web-research) and [P1-M24](phase-1.md#p1-m24--keyboard-shortcuts).

## Implementation prerequisites

Use the [architecture plan](milestone-12-settings-and-ai-backends-architecture.md), [Settings layout](../../ux-settings-information-architecture.md#settings-window-layout), and [AI backend requirements](../../software-architecture.md#analysis-and-publication). On 2026-12-16 the owner chose [alt-ai](https://github.com/pastry-personal5/alt-ai) for Codex model listing and task support checks, which adds `alt-ai` and `tokio` to the desktop crate. Pin alt-ai commit `ea97110`, which contains its P4-M1 requalification, until a tagged release includes it. Get owner approval before adding any other dependency or changing the build. Enable a real backend for a task only after qualifying that model and mode for the task.

## Completion checklist

- [x] Add and remove backend rows and verify that all four types are available. Edit an alias, accept letters, digits, `_`, and `-`, and reject empty aliases, spaces, other characters, more than 32 characters, and an alias another row uses in any letter case. Verify that saved rows and edits survive reopening Settings and restarting the app, and that an unsaved invalid row is discarded on restart.
- [x] Verify that the plus, folder, and minus bitmaps are crisp at the applicable display scales, legible on dark surfaces, and use consistent pointer targets. Exercise each action and check the folder and minus tooltips.
- [x] Show **Profile Home** controls only in Codex and Qwen Code ACP rows. Set the folder by typing or pasting and by choosing it in the native macOS picker. Verify that both entry methods accept a folder path containing spaces, that a missing folder, a file, or a relative path gets an inline error, and that canceling the picker preserves the field value. Verify that the picker accepts only one folder. The owner exempted the live native picker test on 2026-12-17. `tst_Settings.qml` covers the picker result and Cancel.
- [x] Rename an assigned backend and verify that the assignment follows the alias edit. Remove an assigned backend and verify that affected tasks report it as unavailable and require a new selection. Verify that removal leaves the profile folder and its contents intact.
- [x] Verify every task in the planned catalog has a row. Assign different backends to photo title and photo description, and different models or efforts to two rows using the same Codex item. Verify the choices survive restart and that the core resolver returns each task's assigned profile to the deterministic backend.
- [x] Verify in Rust tests that each alt-ai support variant, and each capabilities error convert to the documented core value. Verify that model and effort choices come from the selected Codex backend's model list and follow the selected model. Verify that only alt-ai's selectable efforts appear and that the reported default is preselected. Verify that a missing `codex` command, a failed or slow listing, and an unreadable profile home each show a reason without clearing saved choices. Switch to Claude Code and verify that the Codex controls disappear. Reopen Settings with a saved model or effort that is no longer listed and verify that the row preserves the choice, explains how to resolve it, and resolves to a wait reason.
- [x] Apply a backend to all task rows in one save. Verify that unchanged rows keep their selections, changed Codex rows request model and effort as applicable, and unavailable rows report their own reasons. Verify that a profile resolved before a Settings edit stays unchanged after it.
- [x] With Codex 0.178.0, verify that photo title and description rows assigned to `gpt-5.6-luna` at low effort show as supported. Verify that another effort or model shows alt-ai's reason. With Claude Code 2.1.348 signed in, verify that a Claude Code assignment shows those image tasks as unsupported, because alt-ai's connector has no image path, and the text tasks as supported. Verify that video title and description rows show a reason that points to P1-M16 for every backend, including Claude Code. Verify that a new Ollama - Local row saves the endpoint `http://127.0.0.1:8186`. With the local Ollama server running on that port, verify that Ollama - Local lists its models and shows the photo and text tasks as supported for `qwen3.6:35b-a3b`, and that Qwen Code ACP shows its text tasks as supported and its image tasks as unsupported. With it stopped, verify that **Test Backend** on the Ollama - Local row reports that the server could not be reached and that every task assigned to that row, image and text alike, shows that the model list is unavailable, because Ollama - Local lists its models from the server. The owner accepted this on 2026-12-17 in place of the earlier rule that text-only rows stay supported, which applied to the retired Ollama Qwen type with a fixed model. With a fake `codex` that reports an unqualified version, verify that each Codex row shows a reason and nothing falls back to another backend, model, or effort.
- [x] Verify that **Read files** and **Run commands** start off for a new Codex, Claude Code, or Qwen Code ACP backend, that Qwen Code ACP tasks wait until both are on and the card warns why, that Ollama - Local rows have no permission controls, and that turning on **Run commands** also turns on **Read files** while turning off **Read files** also turns off **Run commands**. Verify that a revoked permission or a changed type or profile home resolves an assignment needing it to a wait reason. Verify that `Profile::access` reports file and command access off for every alt-ai profile the app builds except Qwen Code ACP, which reports `ProviderDecides`.
- [x] Verify first launch shows a call limit of 10,000. Reject 0, 10,000,001, decimals, and non-numeric text with an inline error. A validated default call limit is available to new job setup. Retain the last saved configuration on an invalid edit and a failed save. Show defaults for an unreadable or newer-version preferences file. A newer-version file is never overwritten, and the next valid edit replaces an unreadable one.
- [x] Inspect preferences, logs, and bridge snapshots and verify they contain no secrets or Codex profile contents.
- [x] On the target Mac, open Settings from the app menu and sidebar, verify single-window behavior, and exercise category navigation and controls with the pointer. Run the applicable [required validation](../../contribution-guide.md#required-validation).

## Acceptance evidence so far

The evidence below predates the 2026-12-17 type change, except where it says otherwise. It names the old **Ollama Qwen** type, which used alt-ai's local-only Ollama profile with a pinned model.

Recorded on 2026-12-17 on the target Mac. The app ran from `target/debug` with `AGENTIC_GRAPH_RAG_LIBRARY_SETTINGS` set to a scratch folder, so the owner's preferences were not touched. Peekaboo drove it with foreground input, which the owner approved.

- **Automated.** `make check` passed. Rust tests cover alias, profile home and call limit rules, permission coupling, assignment changes, apply-to-all, the resolver with an injected supported and enabled backend, a resolved profile staying unchanged after an edit, and preferences storage. Storage covers first launch, round trip, a leftover temporary file, an unreadable or group-readable file, and a newer file that is never overwritten. Fake `codex` scripts cover model listing, a missing command, a failed listing, a listing that never answers, an unreadable profile home, and support on Codex 0.178.0 and 0.179.0. One test checks that `Profile::access` reports file and command access off for all three types. `tst_Settings.qml` covers row editing, inline errors, the Codex-only controls, the picker result and Cancel, apply-to-all, permission coupling, and the call limit.
- **Backends.** Codex, Claude Code and Ollama Qwen (now Ollama - Local) were all available. Aliases with a space, a period, or 33 characters showed their messages, and `main` saved. An unsaved row with no profile home was discarded on restart. Saved rows, assignments, models, efforts and the call limit survived restarts.
- **Profile Home.** A relative path, a missing folder, and a file each showed their message. A typed path with spaces saved. Removing a Codex row left its folder and a marker file intact.
- **Task support.**
  - Codex 0.178.0 listed nine models. Choosing `gpt-5.6-luna` preselected its reported default, Medium, which showed alt-ai's unqualified reason. Low showed supported.
  - Claude Code showed photo description as unsupported (no connector path) and build graph triples as supported.
  - Every video row pointed to P1-M16.
  - Review graph triples on Ollama at `127.0.0.1:8186` showed supported. On an Ollama row at an unused port, it showed that observation failed, while the text task stayed supported.
  - **Test Backend** reported that Codex, Claude Code and the running Ollama answered, and that the unused port could not be reached.
  - With `codex` missing from `PATH`, the Codex rows showed a reason and kept their saved choices. A saved `gpt-retired` stayed visible as not listed, with a reason.
- **Assignments.** Renaming the Claude Code row moved its three assignments to the new alias. Removing two assigned Ollama rows showed **Unavailable backend** with a reason. Applying `main` to all tasks kept photo title's model and effort and asked the changed rows for a model.
- **Permissions.** Both permissions started off. **Run commands** turned on **Read files**, and turning off **Read files** turned off **Run commands**. Changing the type and the Codex profile home cleared them. A new Ollama Qwen (now Ollama - Local) row saved `http://127.0.0.1:8186`.
- **Call limit.** First launch showed 10,000. 0, 10,000,001, 1.5 and `abc` showed the inline error, and 500 saved to an owner-only `preferences.json`.
- **Native picker.** The folder picker opened, but on a different Space, where Peekaboo could not reach it. The owner exempted the live picker test on 2026-12-17, so choosing a folder and Cancel are verified in `tst_Settings.qml`.
- **Privacy and window.** Preferences hold only aliases, types, paths, endpoints, models, efforts, permissions and the call limit, and the app log has no Settings entries. Settings opened from the sidebar and from **Preferences...** in the app menu, and a second request reused the one window. The folder and minus tooltips appeared, and the bitmaps were crisp on a 2× display. The owner exempted the 1× display check on 2026-12-17.

### Type change evidence

This evidence uses the type labels of that time. **Qwen Code ACP - Ollama** is now **Qwen Code ACP - Local**, and **Direct Ollama** is now **Ollama - Local**.

Recorded on 2026-12-17 after the type change, with the same scratch settings folder. Qwen Code ACP used a scratch Qwen home that routes `qwen3.6:35b-a3b` through `openai-responses` to Ollama on port 8186, because the owner's `~/.qwen` uses another route. The owner's `~/.qwen` was not changed.

- **Automated.** `make check` passed with 128 Rust tests, the Qt Quick suite passed 75 tests with 17 browser tests skipped, and `qmllint` was clean. A core test checks that every type's table entry has a unique, round-tripping code and a consistent endpoint and grant policy. Another checks that a Qwen Code ACP task waits for both grants. The adapter test asserts `Access::Off` for Codex, Claude Code, and Direct Ollama and `Access::ProviderDecides` for Qwen Code ACP.
- **Types.** The **Type** selector listed all four types. Switching a Claude Code row to Qwen Code ACP showed **Profile Home** with "Enter the profile folder." and kept the saved row until a folder was entered. A new Direct Ollama row saved `http://127.0.0.1:8186` and had no **Profile Home** and no permission controls.
- **Qwen Code ACP.** Installed Qwen Code 0.30.3 passed alt-ai's configuration and transport checks. Build graph triples and answer showed supported, and photo title, photo description, and review graph triples showed unsupported because the connector has no image path. **Answer** waited with the permissions message until both permissions were on, and again after **Read files** was turned off. The permissions card showed the warning. **Test Backend** reported that the backend could not be reached, although Ollama answered the same Responses request directly. Qwen Code 0.30.3 is newer than the 0.29.4 alt-ai qualified.
- **Direct Ollama.** Ollama 0.40.3 listed `qwen3.6:35b-a3b`. With it chosen, photo title showed supported, and a probe showed every photo, triples, and answer task supported. **Test Backend** reported that the backend answered.
- **Fix found live.** Turning on permissions did not start a support check, so the task stayed on "Checking support…". The controller now checks after a permission change.


### Ollama - Local reachability evidence

Recorded on 2026-12-17 after the review fixes. Ollama 0.40.3 was running on `127.0.0.1:8186` and listed `qwen3.6:35b-a3b`. A temporary ignored Rust test, removed after the run, called the app's own `list_models`, `test_backend`, and `support` functions through alt-ai `ea97110` for a new Ollama - Local row with its default settings.

- **Endpoint.** The new row used `http://127.0.0.1:8186`.
- **Models.** alt-ai listed `qwen3.6:35b-a3b`.
- **Test Backend.** The short text prompt completed with a non-empty reply.
- **Task support.** Photo title, photo description, build graph triples, review graph triples, and answer were all supported.

This run covers a running server only. It does not cover the stopped-server case in the checklist, and it did not go through the Settings window.

### Ollama - Local stopped-server evidence

Recorded on 2026-12-17 after P1-M30, with the owner's approval for foreground Peekaboo input. The app ran from `target/debug` with a scratch settings folder. Port 8199 stood in for a stopped server, because nothing listens on it and the connection is refused, as it is when Ollama is stopped. The owner's Ollama on 8186 kept running.

- On `127.0.0.1:8186`, an Ollama - Local row named `local` had **Generate photo title** and **Answer** assigned to `qwen3.6:35b-a3b`, and both showed supported.
- With the row on `127.0.0.1:8199`, **Test Backend** reported "The backend could not be reached." The row reported that the backend did not list its models. Both the photo title row and the Answer row showed "The backend did not list its models, so the saved choices can't be checked.", and each model selector showed `qwen3.6:35b-a3b (not listed)`.
- **Restore Defaults** and **Save** returned the row to `127.0.0.1:8186`, and both tasks showed supported again.
