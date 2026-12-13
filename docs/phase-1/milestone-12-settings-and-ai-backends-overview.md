# P1-M12 — Settings and AI Backends

Status: Planned

Save the owner's AI backend choices, credentials, permissions, and default call limit. Give later jobs a typed configuration they can validate before dispatch.

## Scope

- Populate General and AI backends in the existing Settings window. Keep the four task selectors and the action that applies one backend to all four. Show missing or unsupported capabilities beside the affected task.
- Save credentials in the macOS Keychain. Keep file and command access disabled until the owner enables the relevant backend mode.
- Use a deterministic backend to verify the configuration path. Per-job accounting starts in [P1-M13](milestone-13-recoverable-ai-tasks-and-call-limits-overview.md). Web search providers and shortcut editing belong to [P1-M21](phase-1.md#p1-m21--web-research) and [P1-M24](phase-1.md#p1-m24--keyboard-shortcuts), respectively.

## Implementation prerequisites

Use the [architecture plan](milestone-12-settings-and-ai-backends-architecture.md), [Settings layout](../ux-settings-information-architecture.md#settings-window-layout), and [AI backend requirements](../software-architecture.md#analysis-and-publication). Get owner approval for any dependency or build change before adopting it. Enable a real backend for a task only after qualifying that model and mode for the task.

## Completion checklist

- [ ] Save distinct profiles for description, extraction, review, and answers. Apply one backend to all four and verify that a task with an unsupported capability shows the reason and cannot dispatch.
- [ ] Verify first launch, restart, invalid input, and a failed save. A validated default call limit is available to new job setup. Retain the last saved configuration on an unsuccessful edit.
- [ ] Verify credential save, replacement, missing credential recovery, and permission revocation with synthetic data. Inspect settings, logs, and bridge snapshots for secret leakage.
- [ ] On the target Mac, open Settings from the app menu and sidebar, verify single-window behavior, and exercise category navigation and controls with pointer and keyboard. Run the applicable [required validation](../contribution-guide.md#required-validation).
