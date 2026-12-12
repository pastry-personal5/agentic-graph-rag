# HTML UX prototype

Status: Draft

Open [index.html](index.html) locally in a desktop browser to walk through the planned interface with synthetic accounts and generated sample photos. The prototype runs offline, and reloading restores the sample library. It simulates Google Photos, Takeout processing, graph retrieval and AI settings in memory.

## Walkthrough

| Workflow | Try it |
|----------|--------|
| Search and cited answers | The prototype opens in **Find photos** with `Jeju coast`. Select a result and try **Find similar photos**. Switch to **Ask**, enter `Where did I photograph the Jeju sunrise?`, and open the citation. Close the evidence and check that focus returns to the citation. Switch modes to check that each mode retained its query. |
| Timeline and filtering | In **Browse**, switch from **Capture date and time** to **Google Photos order**. Inspect the gap and unverified items in the travel account. Switch accounts while a travel photo is selected, then enable **Include historical records**. |
| Graph and corrections | Open **Graph** and select **Has theme** on the graph, then choose **Captured at** under **Relationships**. Inspect the photo evidence and change the location with **Correct details…**. Return to **Ask** to see the corrected value in the answer. |
| Import and update prerequisites | Load **Empty library · first Takeout import** from **Demo scenarios**. In **Update library**, open a starting item in the simulated Google Photos timeline. The update requires a completed Takeout import for that account. Complete one in **Import**, return to **Update library**, and start from the retained item. Try switching Google Photos accounts while the update runs, then return to the original account and resume. |
| Run controls and background pane | Load **Running update · source and analysis**. Pause and resume or stop source processing, then inspect the remaining analysis. From any destination, open **Progress** and select **View progress**. Load **Import · call allowance reached** to see the run in **Problems** and try **Review moves and copies**. |
| Pane sizing and focus | Drag the list divider and switch destinations. Expand **Activity**, drag the bottom divider or focus it and use Up/Down, then collapse and reopen the pane. Use Left/Right on the bottom tabs. The pane spans the window and restores its expanded height. Review at 1500 × 900 CSS pixels to approximate the specified minimum window size. |
| Removal and reimport | Select a photo in **Browse**, choose **Remove from library…**, and check the focused Cancel button and consequences. Confirm removal, then select **Allow reimport** in **Removed items**. Run the sample import for the same account to bring the photo back with fresh sample findings. |
| Settings and exceptional states | Open **Settings** from the sidebar or Command–Comma. Change a single AI task or apply one backend to all three, try independent web providers, and change the call limit for future runs. **Demo scenarios** also provides a failed Search request with retry and an Ask response with supporting photos only. |

The browser represents the native settings window and sheets with modal dialogs. The prototype uses still photographs and scripted outcomes. The Qt implementation is where native window behavior, macOS accessibility and live integrations are validated.

Designed from the [GUI specification](../ux-gui.md), [information architecture](../ux-information-architecture.md), [UX terms](../ux-terms.md), and [product behavior](../product-behavior.md).
