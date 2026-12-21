# P1-M36 — GUI and Import Pipeline Polish Overview

Status: Done

Split import setup from history, put import and AI controls where they are used, and make capture-date bulk removal easier to find. Let an import continue when a blocked capture-place lookup would otherwise stop it.

Plan: [Architecture](milestone-36-gui-and-import-pipeline-polish-architecture.md)

The owner approved implementation and requested completion on 2026-12-18.

## Navigation and import views

- Label the existing navigation destinations **Traverse**, **Import**, and **Update**. **Update history** remains inside **Update**.
- Add an **Import view bar** next to the navigation sidebar within **Import**. Its bitmap buttons are **Import Photos** (a photo with an inward arrow) and **Import History** (a clock), in that order. Use each view name as its tooltip and accessible name and show the selected view.
- Remove the Library heading and provide a bitmap navigation toggle with a short animation respecting Reduce Motion. Preserve destination icons and selection in the collapsed rail.
- In **Import Photos**, group setup in **Google account**, **Takeout export**, **Import options**, and **AI call budget** cards. Add information overlays to the account and export headings. Keep an empty export field visible and use a distinct highlighted **Start Import** action below the cards.
- Accept a Gmail name or full Google account address. Show Gmail accounts without the `@gmail.com` suffix on app-owned surfaces, retaining the full address for matching. Offer **Recent accounts** from visible Import History entries, in most-recent order. Complete a typed prefix with Tab or Right Arrow when a suggestion is shown.
- Add **Reimport previously removed photos** to the setup, checked by default. The choice applies to eligible photos in the selected export and is saved with the job for resume. When unchecked, existing removal suppression applies.
- In **Import History**, show import jobs in the list pane and the selected job's details, progress, and available actions in the main pane.

## Settings and blocked imports

- Add **Settings → Import** with **Look up photo capture places**, on by default. When off, the import skips capture-place lookups and sends no photo GPS coordinates to Geoapify. Show **Geoapify usage** and the next eligible lookup time, when known, below the toggle.
- For an import stopped by a required Geoapify lookup, offer **Continue without capture places**. It skips the pending and remaining lookups for that job and preserves results already saved. **Stop and resume later** is the default. Ordinary **Resume** retries the pending lookup when eligible.
- Add **Settings → AI Task** with **Default call limit** and **Task assignments**. Keep 10,000 as the factory call limit and prefill new jobs from the saved default. Keep backend, model, and reasoning-effort selection with the assignment table. Backend connections and permissions stay in **AI backends**.

## Browse by capture time

- Title the capture date tree **Date groups** and the chronological photo list **Timeline**. Move bulk removal to **Remove selected from library…** in the three-dot menu next to the date group heading. Open the existing confirmation for the selected date nodes.

## Scope boundaries

Limit the new job options and Geoapify fallback to Takeout Import. Use the existing Update workflow, library-wide **Allow reimport** action, duplicate matching, and bulk-removal job. This milestone covers moving task assignments and the call-limit default within Settings. Backend configuration and call accounting keep their current behavior.

## Completion checklist

- [x] Verify the three navigation labels and both Import bitmap buttons at the minimum window size. Verify the right panes and selections when opening a job from **Jobs**, switching views, and deleting a history row.
- [x] Import a synthetic export with a previously removed photo under both checkbox values. Verify the default, account isolation, duplicate handling, and saved choice after a restart and resume. Exercise an unconfirmed start and a removal racing import preparation.
- [x] Verify that an import started with capture-place lookup off sends no Geoapify requests and still saves normal photo descriptions. With lookup on, exercise both responses to a simulated provider block and confirm that the pending photo, saved texts and places, job counts, and queue ownership settle correctly after restart.
- [x] Verify both Settings categories, the relocation of existing saved values and assignments, and the effect of a changed default on new jobs versus existing jobs. Verify the estimate and per-job override on **Import Photos**.
- [x] At minimum date-tree width, verify that the removal menu fits its header, enables for a valid selection, and opens the existing confirmation and removal workflow.
- [x] Record applicable [validation](../../contribution-guide.md#required-validation) and [macOS visual verification](../../contribution-guide.md#gui-verification-with-peekaboo). Update affected GUI, Settings, action, glossary, product, and user-guide docs when the behavior ships.

## Implementation evidence

- Peekaboo showed the navigation labels and both Import views at 1500 × 900 using synthetic job data. At the 160-point capture date tree width, the removal button fit below the heading and opened the confirmation for three synthetic items.
- Cargo formatting, Clippy, tests, the desktop build, and QML lint passed for the navigation and removal-row changes. The removal workflow check used a synthetic controller.
- Qt Quick tests passed for Import, MainWindow, Browse, and Google Photos Browser with its local server. The Import tests exercised **Jobs → View progress**, switching Import views with a draft, and clearing a deleted history selection. One Import test remains deferred to P1-M64.
- Settings now routes by category ID. Peekaboo verified **Geoapify usage** and its retry time in **Import**, and **Default call limit** above **Task assignments** in **AI Task**, at 1500 × 900 with synthetic settings. The existing preference schema and assignment IDs serve the relocated controls.
- Cargo and the affected Qt Quick tests passed for the Settings move and start-retry fix. Controller coverage verified that retries retain the original account, export, and call limit, and that a delayed reply cannot clear a different pending start.
- Peekaboo confirmed all main navigation labels fit the 112-point sidebar at 1500 × 900. Single-line Activity entries used 28-point rows with 24-point buttons. The compact bottom strip stayed visible after collapsing the pane.
- Peekaboo showed **Reimport previously removed photos** checked below **Choose Export…** at 1500 × 900 with a synthetic library and confirmed that clicking it cleared the checkbox. The Import Qt Quick suite verified both submitted values, draft restoration, and the locked choice during an unconfirmed start. The controller and core queue tests verified retry and export replacement preserve the saved choice.
- The isolated Neo4j reimport fixture passed with both checkbox values. It verified a fresh media record for an earlier removal, suppression after a later removal and after a repeat removal, account isolation and duplicate reuse, conflicting start replay rejection, and the saved choice after reopening and resuming the queued job. Cargo checks, the desktop build, and lint of the affected QML passed.
- The existing shared removal and Takeout alias suppression regressions passed on separate fresh Neo4j instances.
- Peekaboo verified **Look up photo capture places** checked above **Geoapify usage** and the next lookup time, and **Default call limit** at 10,000 above the **Task assignments** table, in synthetic macOS windows at the minimum size. The blocked import showed the continuation confirmation with **Stop and resume later** focused. Selecting it closed the confirmation and left the import stopped.
- The disposable Neo4j test confirmed zero Geoapify requests with the preference off and successful photo descriptions. It confirmed that the fallback kept previously saved places and descriptions, cleared pending lookups, skipped lookups in the next batch after reopening, and rejected stale or repeated continuation. The existing Takeout and Update capture-place retry fixtures passed independently. The Settings, Import Jobs, and MainWindow Qt Quick suites passed with the documented deferred skip.

## Completion validation

- `make check` passed (111 desktop tests and 79 core tests, with 44 ignored fixture tests). `make dev-build` and `qmllint -I target/cxxqt/qml_modules qml/*.qml` passed after the final QML change.
- The full Qt Quick suite with its local browser server passed 130 tests, with one accessibility test deferred to P1-M64. The Settings and Import tests cover assignment edits, call-limit validation, estimates, draft and saved limit overrides, the updated default for new imports, the capture-place toggle, and the continuation confirmation closing on a stale generation.
- The SQLite migration tests confirmed that saved limits and task assignments survive the preference upgrade and that the added capture-place preference defaults to on. The optional Neo4j job and removal-marker properties use existing labels and indexes, with legacy defaults for existing jobs and markers. No Neo4j schema upgrade is required.
- Fresh disposable Neo4j Community 2026.11.0 instances passed `disposable_neo4j_imports_and_recovers`, `disposable_neo4j_runs_the_job_queue`, `disposable_neo4j_runs_bulk_removal`, `disposable_neo4j_reimports_removed_photos`, and `disposable_neo4j_skips_import_capture_places` during completion verification. Earlier implementation checks cover shared removal, Takeout alias suppression and ordinary capture-place retry in Import and Update. Unrelated Neo4j fixtures are not applicable.
- The earlier Peekaboo captures of the minimum-size Browse removal confirmation, Import views, Settings, and capture-place confirmation were reviewed. The final synthetic preview rendered the stopped import and its continuation action at 1500 × 900. A repeat background click did not open the confirmation while the preview was inactive. The earlier active-window confirmation and the final Qt Quick interaction tests provide the confirmation evidence. The preview was closed after verification.
- Accessibility, keyboard navigation, and long-running live acceptance remain deferred to P1-M64 under the owner-approved test scope.

## Review and follow-up validation

- Import start retries now match the original account, export, call limit, reimport option and capture-place preference. The original request remains replayable after a later limit edit.
- Removing a previously reimported photo assigns its eligible source markers to the latest removal group. The Neo4j reimport fixture confirms that allowing the earlier group cannot clear a later exact-key or qualified-alias removal. The shared-removal fixture confirms that conflicting viewer aliases retain their earlier ownership.
- Continuing without capture places also works when the blocked photo was removed while the job was stopped. The capture-place fixture verifies this case alongside ordinary fallback and restart recovery.
- **Go to Import** from an empty Analyze setup opens **Import Photos**, preserving the draft and prior history selection. The Import Jobs test and Peekaboo checks at 1500 × 900 confirmed the transition, retained account, export and call limit, and restoration of the selected history job.
- `make check` passed (111 desktop and 79 core tests, with 44 ignored fixtures). `make dev-build` and QML lint passed. The full Qt Quick suite passed in offscreen mode (130 passed and one deferred skip) after the native runner could not activate its test windows. Eight fresh disposable Neo4j fixtures passed for reimport, capture-place fallback, ordinary Import and Update capture-place retry, shared removal, bulk removal, the job queue, and full Takeout import recovery.

## Account entry polish

- [x] Verify recent accounts after reopening the library, case-insensitive deduplication, and removal of a suggestion when its last import history entry is deleted.
- [x] Verify Tab and Right Arrow completion, normal text editing, full-address submission, and the abbreviated account labels in Import, Browse, and the Google Photos browser.
- [x] Record Cargo, Qt Quick, disposable-library, and Peekaboo validation.

The disposable `disposable_neo4j_deletes_import_history_entries` fixture passed. Controller tests verified that a Gmail name becomes a full address before submission and that old-library history updates are ignored. The Qt Quick suite verified both completion keys, ordinary cursor movement, recent-account selection, full-domain retention, and abbreviated labels. `make check` passed (111 desktop and 79 core tests, with 44 ignored fixtures), as did `make dev-build`, QML lint, and the full offscreen Qt Quick suite (131 passed and one deferred skip). Peekaboo confirmed the inline suggestion and recent-account dropdown at 1500 × 900 with synthetic data and verified that selecting a shortened Gmail account filled the field. The popup was opened by the synthetic preview after the background selector click was unavailable. The ordinary popup interaction was verified by Qt Quick. Other Neo4j fixtures are not applicable to this presentation and account-history change.

## Navigation and setup polish

- [x] Verify collapse and expand, restored sidebar state, and selection in both modes.
- [x] Verify the Date groups menu at 160 points and the existing bulk-removal confirmation.
- [x] Verify the four Import Photos cards, empty export field, help overlays, distinct primary action, and existing account and call-limit behavior.
- [x] Record automated and macOS visual checks.

`make check` passed (111 desktop and 79 core tests, with 44 ignored fixtures), as did the desktop build, QML lint and the full offscreen Qt Quick suite (132 passed and one deferred skip). Peekaboo confirmed expanded and collapsed navigation, the Date groups and Timeline headings at the minimum date-tree width, and the date-group menu opening the three-item removal confirmation in a synthetic library. The preview also showed the empty export field, the blue enabled Start Import action, the four cards and the AI call estimate, and confirmed that switching between the help buttons closes the previous overlay. The synthetic preview was closed. The GUI-only changes do not require additional Neo4j fixtures. The app reads Reduce Motion from macOS for each toggle. Its live accessibility test remains deferred to P1-M64.
