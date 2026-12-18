# P1-M36 — GUI and Import Pipeline Polish Overview

Status: Active

Split import setup from history, put import and AI controls where they are used, and make capture-date bulk removal easier to find. Let an import continue when a blocked capture-place lookup would otherwise stop it.

Plan: [Architecture](milestone-36-gui-and-import-pipeline-polish-architecture.md)

The owner approved implementation on 2026-12-18. Keep the milestone open until the owner explicitly requests closure.

## Navigation and import views

- Label the existing navigation destinations **Traverse**, **Import**, and **Update**. **Update history** remains inside **Update**.
- Add an **Import view bar** next to the navigation sidebar within **Import**. Its bitmap buttons are **Import Photos** (a photo with an inward arrow) and **Import History** (a clock), in that order. Use each view name as its tooltip and accessible name and show the selected view.
- In **Import Photos**, show the Google account and Takeout export setup in the main pane. Use **Start Import** as the primary action and place the editable **Call limit** and call estimate beside it.
- Add **Reimport previously removed photos** to the setup, checked by default. The choice applies to eligible photos in the selected export and is saved with the job for resume. When unchecked, existing removal suppression applies.
- In **Import History**, show import jobs in the list pane and the selected job's details, progress, and available actions in the main pane.

## Settings and blocked imports

- Add **Settings → Import** with **Look up photo capture places**, on by default. When off, the import skips capture-place lookups and sends no photo GPS coordinates to Geoapify. Show **Geoapify usage** and the next eligible lookup time, when known, below the toggle.
- For an import stopped by a required Geoapify lookup, offer **Continue without capture places**. It skips the pending and remaining lookups for that job and preserves results already saved. **Stop and resume later** is the default. Ordinary **Resume** retries the pending lookup when eligible.
- Add **Settings → AI Task** with **Default call limit** and **Task assignments**. Keep 10,000 as the factory call limit and prefill new jobs from the saved default. Keep backend, model, and reasoning-effort selection with the assignment table. Backend connections and permissions stay in **AI backends**.

## Browse by capture time

- Place the bulk removal button in a dedicated row below the capture date tree header and above the tree items. Use the trash icon and visible **Remove…** text, with **Remove selected from library…** as the tooltip and accessible name. Open the existing confirmation for the selected date nodes.

## Scope boundaries

Limit the new job options and Geoapify fallback to Takeout Import. Use the existing Update workflow, library-wide **Allow reimport** action, duplicate matching, and bulk-removal job. This milestone covers moving task assignments and the call-limit default within Settings. Backend configuration and call accounting keep their current behavior.

## Completion checklist

- [x] Verify the three navigation labels and both Import bitmap buttons at the minimum window size. Verify the right panes and selections when opening a job from **Jobs**, switching views, and deleting a history row.
- [ ] Import a synthetic export with a previously removed photo under both checkbox values. Verify the default, account isolation, duplicate handling, and saved choice after a restart and resume. Exercise an unconfirmed start and a removal racing import preparation.
- [ ] Verify that an import started with capture-place lookup off sends no Geoapify requests and still saves normal photo descriptions. With lookup on, exercise both responses to a simulated provider block and confirm that the pending photo, saved texts and places, job counts, and queue ownership settle correctly after restart.
- [ ] Verify both Settings categories, the relocation of existing saved values and assignments, and the effect of a changed default on new jobs versus existing jobs. Verify the estimate and per-job override on **Import Photos**.
- [ ] At minimum date-tree width, verify that the new removal row fits, enables for a valid selection, and opens the existing confirmation and removal workflow.
- [ ] Record applicable [validation](../contribution-guide.md#required-validation) and [macOS visual verification](../contribution-guide.md#gui-verification-with-peekaboo). Update affected GUI, Settings, action, glossary, product, and user-guide docs when the behavior ships.

## Implementation evidence

- Peekaboo showed the navigation labels and both Import views at 1500 × 900 using synthetic job data. At the 160-point capture date tree width, the removal button fit below the heading and opened the confirmation for three synthetic items.
- Cargo formatting, Clippy, tests, the desktop build, and QML lint passed for the navigation and removal-row changes. The removal workflow check used a synthetic controller.
- Qt Quick tests passed for Import, MainWindow, Browse, and Google Photos Browser with its local server. The Import tests exercised **Jobs → View progress**, switching Import views with a draft, and clearing a deleted history selection. One Import test remains deferred to P1-M64.
- Settings now routes by category ID. Peekaboo verified **Geoapify usage** and its retry time in **Import**, and **Default call limit** above **Task assignments** in **AI Task**, at 1500 × 900 with synthetic settings. The existing preference schema and assignment IDs serve the relocated controls.
- Cargo and the affected Qt Quick tests passed for the Settings move and start-retry fix. Controller coverage verified that retries retain the original account, export, and call limit, and that a delayed reply cannot clear a different pending start.
- Peekaboo confirmed all main navigation labels fit the 112-point sidebar at 1500 × 900. Single-line Activity entries used 28-point rows with 24-point buttons. The compact bottom strip stayed visible after collapsing the pane.
