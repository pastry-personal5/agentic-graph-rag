# P2-M31 — Compact slideshow bar

Status: Done

Keep the follow-up option of Update library on the existing lines of the slideshow bar, so that it adds no row and leaves more room for Google Photos.

[Architecture](milestone-31-compact-slideshow-bar-architecture.md) · [Phase 2](phase-2.md#p2-m31--compact-slideshow-bar)

## Owner request

On 2026-12-26 the owner asked for a GUI fix to Update: the option for the job after a finished update takes no new row, and the bar is laid out compactly around it.

## Scope

- Place **Analyze new items when done** under **Slideshow interval**, on the line that already holds the call estimate.
- Show the follow-up call limit, estimate, explanation and web search state in a popover, so that turning the option on doesn't change the height of the bar.
- Keep what the option does, its default of off, and the values that a start sends.

Import and Analyze setup keep their layout. Finishing an update before the end of the timeline, and offering Review directly after an update, are outside this milestone.

## Completion checklist

- [x] At 1000, 900 and 700 pixels wide, the option adds no row, and the bar has the same height with the option off and on. With the default call limit, no control is cut off or overlaps another.
- [x] Turning the option on opens the popover with the limit, the estimate, the web search state, and the note that stopping the slideshow starts nothing. The popover can be opened again while the option is on.
- [x] An invalid follow-up limit keeps **Start slideshow** off, and the bar gives the reason while the popover is closed.
- [x] Escape closes the popover and returns focus to the option, and the new button has an accessible name.
- [x] Import and Analyze setup look and behave as before.
- [x] A QML review of the finished change has no open findings.
- [x] The applicable [required validation](../contribution-guide.md#required-validation) passes, and the [GUI guidelines](../ux-gui.md) and [user guide](../user-guide.md) describe the new layout. Record blocked checks.

## Evidence

Recorded on 2026-12-26.

- `make check` passed with 704 tests, including all seven `SlideshowBar` cases. Report `target/test-runs/run-g_igtslq/report.json`. The new cases compare the height of the bar with the option off and on at the three widths, and cover the popover, an invalid limit, Escape and focus.
- `make test-focused SUITES=native` passed all four suites. Report `target/test-runs/run-m2rfogr2/report.json`. The Analyze screenshot shows its setup unchanged.
- The bar was viewed offscreen at 1000, 900 and 700 pixels, and in the app on a disposable library through the native helper. The popover opens over the Google Photos page, and the bar keeps its height. With a one-line estimate, the bar is 85 pixels high at each width, down from 120.
- **Known limit:** at 700 pixels, a changed call limit shows **Use default**, which pushes **Start slideshow** past the edge of the bar. The earlier layout did this too: the button ended at 733 pixels, and now ends at 741.
- The QML review found no defects. Its linter reports only property order and icon notation, and `qmllint` reports nothing on the changed lines.
- **Not checked:** starting an update from the new bar with a signed-in account. Qt Quick tests cover the values that a start sends. Database suites don't apply, because only QML changed. Checks of the whole keyboard path and accessible names are [exempt until P2-M28](../contribution-guide.md#test-scope-by-milestone).
