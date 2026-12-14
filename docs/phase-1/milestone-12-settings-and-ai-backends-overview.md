# P1-M12 — Settings and AI Backends

Status: Planned

Save the owner's AI backend choices, credentials, permissions, and default call limit. Give later jobs a typed configuration they can validate before dispatch.

## Scope

- Add the [backend table](../ux-settings-information-architecture.md#ai-backends-layout) to **Settings → AI backends**. The **Add backend** button adds an editable row. Each row has a **Type** selector, an editable **Alias**, a **Profile Home** field for Codex, and a **Remove** button.
- Offer **Codex**, **Claude Code**, and **Ollama Qwen**. Require a nonempty alias made of ASCII letters, digits, underscores, or hyphens. For Codex, let the owner type or paste a folder path or choose a folder in the native macOS folder picker.
- Use simple bitmap controls for **Add backend**, **Choose Folder…**, and **Remove backend**. Keep the add label visible and provide tooltips for the folder and minus buttons. Use a text button for **Apply backend to all tasks…**. [Settings GUI](../ux-gui.md#settings)
- Add a [Task assignments card](../ux-settings-information-architecture.md#task-assignments) with **Task**, **AI Backend**, **Model**, and **Reasoning Effort** columns. Assign a saved backend to each AI task category, including independent photo title and description tasks. Let the owner choose a supported model and reasoning effort for each Codex assignment. Retain the action to apply one backend to all tasks and show unavailable assignments beside the affected task.
- Populate **General** with the default call limit.
- Save credentials in the macOS Keychain. Keep file and command access disabled until the owner enables the relevant backend mode.
- Use a deterministic backend to verify the configuration path. Per-job accounting starts in [P1-M13](milestone-13-recoverable-ai-tasks-and-call-limits-overview.md). Web search providers and shortcut editing belong to [P1-M21](phase-1.md#p1-m21--web-research) and [P1-M24](phase-1.md#p1-m24--keyboard-shortcuts), respectively.

## Implementation prerequisites

Use the [architecture plan](milestone-12-settings-and-ai-backends-architecture.md), [Settings layout](../ux-settings-information-architecture.md#settings-window-layout), and [AI backend requirements](../software-architecture.md#analysis-and-publication). Get owner approval for any dependency or build change before adopting it. Enable a real backend for a task only after qualifying that model and mode for the task.

## Completion checklist

- [ ] Add and remove backend rows and verify that all three types are available. Edit an alias, accept letters, digits, `_`, and `-`, and reject empty aliases, spaces, and other characters. Verify that saved rows and edits survive reopening Settings and restarting the app.
- [ ] Verify that the plus, folder, and minus bitmaps are crisp at the applicable display scales, legible on dark surfaces, and use consistent pointer targets. Exercise each action and check the folder and minus tooltips.
- [ ] Show **Profile Home** controls only in Codex rows. Set the folder by typing or pasting and by choosing it in the native macOS picker. Verify that both entry methods accept a folder path containing spaces, that an invalid folder gets an inline error, and that canceling the picker preserves the field value.
- [ ] Rename an assigned backend and verify that the assignment follows the alias edit. Remove an assigned backend and verify that affected tasks report it as unavailable and require a new selection. Verify that removal leaves the profile folder and its contents intact.
- [ ] Verify every task in the planned catalog has a row. Assign different backends to photo title and photo description, and different models or efforts to two rows using the same Codex item. Verify the choices survive restart and deterministic dispatch uses the assigned profiles.
- [ ] Verify that model and effort choices follow the selected Codex item and model. Switch to Claude Code or Ollama Qwen and verify that the Codex controls disappear. Reopen Settings with a saved model or effort that has become unavailable and verify that the row preserves the choice, explains how to resolve it, and blocks dispatch.
- [ ] Apply a backend to all task rows in one save. Verify that unchanged rows keep their selections, changed Codex rows request model and effort as applicable, and unavailable rows report their own reasons. Verify that editing Settings does not redirect a queued task.
- [ ] Verify first launch, restart, invalid input, and a failed save. A validated default call limit is available to new job setup. Retain the last saved configuration on an unsuccessful edit.
- [ ] Verify credential save, replacement, missing credential recovery, and permission revocation with synthetic data. Inspect settings, logs, and bridge snapshots for secret leakage.
- [ ] On the target Mac, open Settings from the app menu and sidebar, verify single-window behavior, and exercise category navigation and controls with the pointer. Run the applicable [required validation](../contribution-guide.md#required-validation).
