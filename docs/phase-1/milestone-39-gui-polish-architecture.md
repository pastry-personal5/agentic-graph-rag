# P1-M39 — GUI Polish architecture

Status: Done

Reuse the existing workspace view bar and desktop palette across Browse, Analyze and Update. Keep the current library and job controller contracts, with an additional Browse view field for whole-scope selection.

[Overview](milestone-39-gui-polish-overview.md)

## Delivery

1. Expose whole-scope selection from the Browse controller. Give selected timeline rows a visible checkmark and a highlight independent of keyboard focus. Show the selection while its count is pending. Show the selection summary in Item details during a bulk selection.
2. Route Removed items from the Browse view bar without changing the underlying timeline order. Refresh the open view after a removal commits or a bulk removal job with committed changes settles. Share a padded card surface between Item details, Graph details and graph evidence. Group Browse findings by purpose and keep captured dates and visual findings easy to scan. Return to the preview when the selected item changes. Use compact bitmap attribution controls and confirm the destination before opening a browser.
3. Keep the Traverse node header and tabs in place. Card boundaries group the selected node, relationship sets, supporting evidence and status. Keep the existing selected-relationship scroll behavior.
4. Route Analyze setup and history from the secondary sidebar. Opening a job selects History and shows progress alongside the history list.
5. Route Update setup and history from the secondary sidebar. Keep the selected update available to the existing browser progress workflow.
6. Run the applicable Qt Quick suites and inspect the native views with synthetic data. See the [validation evidence](milestone-39-gui-polish-overview.md#validation-evidence) for the pending native check.
