# P1-M36 — GUI and Import Pipeline Polish Architecture

Status: Done

Reuse the existing workspace panes and durable import queue. Persist import choices at submission and settle a skipped capture-place lookup through the same recovery path that owns the pending work.

Plan: [Overview and completion checklist](milestone-36-gui-and-import-pipeline-polish-overview.md)

## Desktop workspace

- In `qml/MainWindow.qml`, change the navigation labels while keeping destination and shortcut IDs stable. Keep the selected Import view independent of the selected job ID. Route a new import and **Go to Import** from Analyze to **Import Photos**. Route a job opened from **Jobs** or a successful start to **Import History**. Reuse `ImportSetup`, `ImportHistory`, `ImportProgress`, and the existing upgrade, file picker, history deletion, and focus paths. Show a useful empty state when History has no selected job. Keep setup drafts when switching views, clear a deleted history selection in place, and preserve the current distinction between import, update, and Analyze jobs.
- Put the **Import view bar** in the workspace's `sideBar` slot and follow the Browse view bar's bitmap, tooltip, focus, and selection conventions. Use `listContent` for import history and `destinationContent` for the setup or selected job. Use the existing responsive list-pane sizing.
- In `qml/CaptureDateTree.qml`, title the pane **Date groups** and move the existing removal control into its header menu. Keep its selection and resolving guards and reuse the existing confirmation with its frozen set of items. Title the chronological photo list **Timeline**. [P1-M35 confirmation and removal plan](milestone-35-browse-layout-and-bulk-removal-architecture.md)

- In `MainWindow`, collapse the navigation sidebar to an icon rail without replacing the navigation component. Persist the collapsed state through `LayoutSettings`. Animate the user-initiated width transition only when macOS Reduce Motion is off.

## Settings and import submission

- In Import Photos, accept a Gmail name or an email address through `Account::from_google_input`. Expand a bare name to `@gmail.com` before building the durable request. Keep strict full-address validation at the Google Photos and Takeout evidence boundaries. `Jobs::import_accounts` reads distinct accepted import addresses from visible history, ordered by the newest request for each account. Refresh the suggestions when the library opens, an import is accepted, or a history entry is deleted. Use `GoogleAccountField` for prefix completion, and a recent-accounts selector for direct selection. Tab and Right Arrow complete a suggestion only while it is displayed. Use the shared QML account display function to remove the Gmail suffix in app-owned labels and preserve the full stored addresses for account matching.

- In `qml/SettingsWindow.qml`, route panels by category ID so inserting categories preserves selection. Split the current `SettingsGeneral` content between **Import** and **AI Task**. Reuse the Geoapify usage read model and its local refresh. Move `SettingsTasks` with its existing bulk action, backend/model selectors, and validation. Share backend type labels with the backend editor and permissions pane. Keep saved assignment IDs and call-limit preferences. Existing controls such as AI call pacing retain their current location.
- Persist **Look up photo capture places** through `src/settings_controller.rs` and the existing SQLite preference store. A preference database without the new value defaults to on. Use the preference as the default for future Import submissions. Keep API-key resolution, quota accounting, and stored places under the existing capture-place rules. [P1-M31 preferences](milestone-31-sqlite-preferences-architecture.md) · [P1-M34 capture places](milestone-34-photo-capture-place-architecture.md)
- Bind reimport and capture-place choices to the import request in `src/job_controller.rs`, then carry them through `src/job_worker.rs`, the core queue, and `src/local_library/jobs.rs` to the Takeout runner. Store the options when the job is first accepted and include them when checking the identity of a retried start. Reuse the same request ID, options, export, account, and call limit when a start reply is uncertain. Resuming or replacing a job's export reuses its saved options. Treat an existing job without the new fields as using legacy behavior, with removal suppression on and capture-place lookup on. Keep the new reimport default for newly submitted jobs.
- Save a digest of the original import request with new jobs. Checking a replay against the digest also permits a valid original request to find the job after its call limit or export has been edited. Jobs created before the digest was introduced retain their legacy replay handling.

- Lay out the Import Photos setup in four cards with the primary action below them. Use anchored help popups in the account and export cards, and a read-only export field. Display the call estimate and metering rules in **AI call budget**, using the existing per-job limit field.

## Reimport previously removed photos

Apply the choice in Takeout preparation and `src/local_library/imports.rs`, where the batch resolves account-scoped removal markers for exact Takeout source keys and qualified viewer aliases. When enabled, admit eligible photos from that job's export to the existing matching and write path. Use the existing checks for usable media, byte identity, and source binding. With no surviving match, the import creates a new record with fresh evidence. Keep the override local to the job and leave the global **Allow reimport** operation responsible for clearing removal groups. Preserve normal suppression for unchecked jobs and for media outside the checkbox's photo scope. [P1-M11 removal and reimport](milestone-11-removal-and-reimport-architecture.md)

Recheck the suppression revision at the batch commit fence. A removal that lands after a batch's preparation invalidates the prepared decision. Bind reimport eligibility to durable removal identity or ordering at job acceptance. This keeps a photo removed after acceptance suppressed across retries and restarts, including if the photo was removed again after an earlier import. When a reimported source is removed again, move its eligible marker to the latest removal group so **Allow reimport** on an older group cannot clear it. Preserve the existing ownership rule for conflicting viewer aliases. Replaying a batch receipt settles the original outcome once. Cover exact-key and qualified-alias matches, failed media preparation, existing duplicates, and a subsequent removal of a reimported photo.

## Capture-place stop and fallback

In the Takeout runner and `src/local_library/places.rs`, use the job's saved lookup choice before enrolling or dispatching capture-place work. An import with lookups disabled settles its descriptions and source receipts without a Geoapify lookup. Keep source metadata and previously published places readable.

Use the existing typed capture-place stop reason to expose **Continue without capture places** in `qml/ImportProgress.qml`. Accept the action for the current stopped job generation, including when the blocked photo was removed after the stop. Persist the per-job lookup override and the pending work's skipped disposition before resuming through the existing queue rules. Record a skip as a job decision. A provider no-match remains its own outcome. Gate stale and repeated actions so the transition settles once and leaves already committed descriptions, places, and call counts intact. Keep ordinary **Resume** on the existing lookup retry path. Recheck independent stop reasons, including the AI call limit, through the normal resume path. [P1-M34 stop and resume](milestone-34-photo-capture-place-architecture.md#automatic-stop-and-resume)

## Delivery and verification

1. Wire the Import views, navigation labels and Browse removal menu through the existing workspace. Verify pane routing, normal job entry points, and the minimum window and date-tree widths.
2. Move the Settings panels and wire the saved defaults. Verify that an existing preferences database keeps its values and assignments and that a new job receives the intended defaults.
3. Persist job policy, then add Takeout suppression handling and the capture-place fallback. Verify unconfirmed starts, restart and retry, suppression races, and queue transitions with synthetic exports and scripted Geoapify results.
4. Run applicable [Cargo and Qt Quick checks](../contribution-guide.md#required-validation), disposable import, queue, and capture-place fixtures from [Test data](../contribution-guide.md#test-data), and [Peekaboo verification](../contribution-guide.md#gui-verification-with-peekaboo). Include an upgrade fixture if persistence changes require a schema upgrade. Record the evidence in the overview and keep the milestone open until the owner requests closure.
