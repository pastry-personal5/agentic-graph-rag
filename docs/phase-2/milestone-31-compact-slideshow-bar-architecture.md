# P2-M31 — Compact slideshow bar architecture

Status: Done

Rearrange the setup controls in the slideshow bar and move the follow-up details into a popover. Only QML, its tests and docs change.

[Overview and checklist](milestone-31-compact-slideshow-bar-overview.md)

## Current layout

[`SlideshowBar`](../../qml/SlideshowBar.qml) stacks a row of controls above [`FollowUpOption`](../../qml/FollowUpOption.qml). The option takes a full-width row while off, and grows by its explanation, web search state, limit and estimate while on. The space under **Slideshow interval** stays empty, although the call limit beside it already has an estimate line.

## Layout

```text
Slideshow interval [15] seconds      Call limit [10000]                    [Start slideshow]
[x] Analyze new items when done (i)  No metered AI calls are expected.
```

The popover opens below the option, over the page:

```text
Follow-up call limit [10000] [Use default]
At least 120 calls
Adds a separate analysis job when the slideshow reaches the end.
Stopping the slideshow starts nothing.
Web search: On
```

- Put the interval controls and the option in one column, as the first cell of the existing row. The option is about as wide as the interval controls, so the row should need little or no extra width.
- Show the button that reopens the popover only while the option is on. Turning the option on opens the popover, so the owner sees the note about stopping. Closing the popover keeps the choice.
- While the follow-up limit is invalid, show the reason in the bar's existing status label.
- Hide the option and close the popover while a slideshow runs or can be resumed. The bar already hides the option in those states.

## Approaches

| Approach | Result |
| --- | --- |
| Use the empty line under the interval, with a popover for details | Chosen. It adds no row and little width, and the bar keeps one height. |
| Put everything on one line | Rejected. By estimate, the row is too wide for a 900-pixel bar once the option is added. |
| Use the empty line, and show the limit in the bar while the option is on | Rejected. By estimate, the second limit doesn't fit beside the first at 900 pixels, so the bar would grow again. |

## Components

Add a `compact` property to `FollowUpOption`, off by default, that shows its details in a `Popup` instead of beside the checkbox. The draft, validation and `value` stay in one place, and Import and Analyze setup don't set it. Follow the popover style of [`InfoHelpButton`](../../qml/InfoHelpButton.qml).

## Sequence

1. Add failing cases to `tests/tst_SlideshowBar.qml` for equal height with the option off and on, the popover, the invalid limit, the keyboard path, and the three widths. Update the existing follow-up case, which reads the details in the bar.
2. Change `FollowUpOption` and `SlideshowBar`. Run the `qml-shell` suite, and the Import and Analyze suites for the shared component.
3. Review the change with `qt-qml-review` and fix its findings.
4. View the bar offscreen at each width, then run `make check` and the native suites. The bar shows before sign-in, so view it in the app on a disposable library.
5. Update the GUI guidelines and user guide in the same change.
