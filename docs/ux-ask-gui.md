# Ask GUI

Status: Active

This specification defines the Ask chat controls, layout, reasoning, and response delivery. See the [Ask information architecture](ux-ask-information-architecture.md) for navigation, chat structure, and evidence.

## Main pane

```text
Main toolbar
┌──────────────┬───────┬───────────────────────────────────────────────┐
│ Navigation   │ Search│ Account  [All accounts ▾]          New Chat   │
│              │ views ├───────────────────────────────────────────────┤
│ Search       │  ◇    │                                 [Question]    │
│ Browse       │  ◈    │                                               │
│ Traverse     │       │ Ask                                           │
│ …            │       │ ▸ Reasoning                                   │
│              │       │ Answer with inline evidence links             │
│              │       │ [Supporting photo] [Supporting video · 0:04]  │
│              │       │                                               │
│              │       │ [Ask a question…                  ] [Send]    │
├──────────────┴───────┴───────────────────────────────────────────────┤
│ Activity · Jobs · Problems                                            │
└──────────────────────────────────────────────────────────────────────┘
```

- Keep the account selector in a slim header. Offer **New Chat** after the first message. Starting over with visible chat content or a draft asks whether to clear the current session. A confirmation supersedes any running request. Scope changes apply to the next send. Each question remembers the scope under which it ran, and older turns retain their original scope label when it differs from the current selector.
- Center the transcript and composer on the same reading column, with a proposed maximum width of 760 logical points and 24-point side insets. Tighten only the insets when space is scarce. Use the existing dark palette, macOS system font and focus treatments. Align user messages to the trailing edge in a subtle filled bubble. Align **Ask** responses, reasoning disclosures and supporting items to the leading edge. Let text wrap and be selected and copied.
- Anchor the composer to the bottom of the content pane, above the separate full-width bottom pane. Only the transcript scrolls. Keep the composer and its actions usable at the minimum window size with the bottom pane expanded. Grow the editor from one to five lines, limited by available height, then scroll the editor internally.
- The first chat can open with the composer ready and no messages. Use **Ask a question…** as the field's placeholder and **Ask a question** as its accessible name. On desktop, use the existing control scale for the input and button, with the button aligned to the editor's bottom edge.
- When invoked through **Ask about this item**, place a compact reference above the editor with its thumbnail or video poster, title or capture time, and a **Remove reference** action. Keep the reference visible as part of the submitted user message and clear it from the next draft after Send. Changing the account invalidates an incompatible reference and explains why it needs reselection.
- Show messages oldest to newest. Follow new content only when the reader is near the bottom or explicitly sends a new question. If they scroll up, hold the visible message and offset as content arrives. Show **Jump to Latest** just above the composer while new content is below it. Background streaming never moves keyboard focus.

## Compose and send

| Input | Behavior |
| --- | --- |
| Enter or Return in the composer | Send the question when ready and it contains non-whitespace text. Preserve its line breaks. An active input method gets the key first to commit composition. |
| Shift–Enter or Shift–Return | Insert a newline. Pasted multiline text remains a draft. |
| **Send** | Same action as Enter. Disable it for a blank draft or while a response is in flight. |
| **Stop** | Appears in the Send position for an active request. Stops updates to that reply and requests cancellation. Keep the submitted question and any currently valid evidence. |

After sending, append the user message immediately, clear the composer and keep focus there so the owner can draft the next question while Ask works. Allow one active request per chat. A stopped or failed reply has a local **Retry** action when another explicit request is appropriate. Retrying an uncertain call follows the existing attempt reconciliation rules. A queued response can never overwrite another message.


See the [Ask chat structure](ux-ask-information-architecture.md#chat-and-turns) for follow-up context and scope.

## Reasoning, streaming and evidence

- Begin the assistant message immediately with a compact **Reasoning** disclosure and concrete activity such as “Finding matching items…”, “Checking the event and place…” or “Verifying photo evidence…”. While running, show the latest meaningful stage in the disclosure header. Leave the body collapsed by default and honor the user's toggle. Keep the disclosure after completion, adjacent to its answer.
- The expanded body shows a brief, readable account of the investigation assembled from accepted actions and verified results. It can include a concise rationale supplied for an accepted model action and checked against the actual result. Include the interpreted filters, what the app checked, the relevant graph path, and any ambiguity or missing coverage. For example, “Found two events named Harbor Run. Checked the event linked to the selected video and verified its recorded location.” Use the displayed source links for the actual path and claim versions.
- Present verified answer blocks progressively when the assigned backend and reply format support it. Each visible block arrives with its citations. While a response uses an atomic structured reply, keep the live reasoning and evidence states visible and reveal the verified answer together at completion. Use the same message layout for both paths. Keep provider deltas internal to the transport and validator. [Streaming contract](archive/phase-1/milestone-22-ask-architecture.md#chat-context-and-delivery)
- Present the synthesized answer in readable paragraphs or concise lists with inline evidence links next to the claims they support. Label provisional findings and distinguish a recorded observation from an identity or real-world conclusion. For a partial answer, show the supported portion and identify the unresolved part. After each answer, show only its deduplicated supporting media, with a thumbnail or video poster, title or capture date, and a timestamp for frame support. Wrap the previews at narrower widths. For long lists, page within that message. An exact count can link to the full scoped matching set from that turn.
- Open a citation in the same content pane using the existing media and evidence presentation. Display the cited text or observation and exact media or video timestamp. **Back to Chat** returns to the invoking message and citation focus. Esc dismisses this evidence view. If the original citation became invalid, return to the associated message or composer and explain the changed result. During revision revalidation, disable stale citation controls and withdraw their associated answer blocks until verified. Keep the draft and investigation alive while the owner inspects evidence.
- Use inline states in the assistant message for clarification, unavailable backend, no matches, insufficient support, interruption, and stale evidence. For an ambiguous request, retain resolved filters and show the unresolved filter, available app-resolved choices, and the next action. Submitting a clarification creates a new turn linked to the original question. For an unavailable backend, offer **Open AI Task Settings** when configuration could help. When written support is insufficient, preserve the verified media under the same message. Keep tentative paths clearly labeled.

The design uses dark desktop Qt controls, progressive disclosure, contextual progress messages, and predictable focus. [Apple HIG Layout](https://developer.apple.com/design/human-interface-guidelines/layout) · [Generative AI](https://developer.apple.com/design/human-interface-guidelines/generative-ai) · [Focus and selection](https://developer.apple.com/design/human-interface-guidelines/focus-and-selection)

## Acceptance walkthrough

- [x] Open Search and switch between Basic Search and Ask. Confirm saved-text search, similarity, account filtering, selection and list scroll are preserved. Return to Ask with a draft and existing messages in place. The Search and Ask Qt Quick checks and native mode switch verified the independent state.
- [x] Invoke **Ask about this item** for a saved photo and video. Confirm the reference is visible and can be removed, is bound to the correct turn at Send, and cannot bypass the selected account scope. The Qt Quick entry-point and composer tests exercised both media kinds, scope validation and submission.
- [x] Confirm the composer stays above the bottom pane, wraps and scrolls correctly, and keeps input focus after Send. Check Enter, Shift–Enter and input-method composition according to the project test scope. The native and Qt Quick composer checks passed, with keyboard navigation and accessibility qualification reserved for M64.
- [x] Stream a fixture reply and exercise the terminal-only fallback. Check that Reasoning stays with its turn, accepted answer blocks carry citations, older messages stay anchored during updates, and **Jump to Latest** restores following. A streamed terminal failure withdraws invalid blocks, and late events after Stop or New Chat cannot update the transcript. The framed and terminal workflow tests, live qualification, Qt Quick scroll test and desktop delivery guard tests passed.
- [x] Open a cited video frame and return to the same position. Change or remove the source during delivery and verify the message updates without showing stale evidence. The native walkthrough displayed the 3.5-second frame and excerpt, returned to the originating turn and withdrew the stale answer and open citation upon a synthetic source change. The disposable tests exercised changes during delivery and removal.
- [x] Stop a reply, switch views during another, and change account before a follow-up. Verify delivery and context stay bound to the intended chat, scope and turn. The composer Stop, mode switching, scoped follow-up and delivery-generation checks exercised the state boundaries.
- [x] Verify the planned layout in the dark macOS app at 1500 × 900 and a wider size, with the bottom pane collapsed and expanded. Peekaboo verified the composer in both pane states. The wider outer window reached the host's 1512-point display limit. [Implementation evidence](archive/phase-1/milestone-22-ask-overview.md#implementation-evidence)
