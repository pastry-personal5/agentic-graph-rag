# P1-M22 — Ask Information Architecture and GUI

Status: Planned

Ask is a chat about the local photo library inside Search. The chat grows upward from a fixed composer and keeps each answer next to the reasoning and media evidence that support it.

## Information architecture

The primary navigation selects **Search**. A 44-point [Search view bar](../ux-terms.md#destination-components) sits immediately to its right and uses the existing workspace view bar pattern. Its bitmap buttons appear in this order.

| Icon button | Opens | Layout |
| --- | --- | --- |
| Magnifying glass, **Search** | Existing saved-text search, including its similarity view | Existing results list, account filter and item details. **Search photos** remains the field label. |
| Conversation bubble, **Ask** | The current chat for the open library | One content pane with a scrollable transcript and fixed composer. Supporting media and evidence live inside the chat. |

Select the **Search** view on the first visit. Remember the selected view while the library stays open. Command–F explicitly selects **Search** and focuses its field. The **Ask a question** command explicitly selects **Ask** and focuses the composer. The icon buttons expose tooltips, accessible names, selected states and visible focus. Reuse the existing magnifying-glass bitmap and match its visual weight for the conversation bubble at standard and Retina sizes.

Switching views preserves drafts, account choices, Search results and selection, and Ask transcript position independently. A reply may finish while Ask is hidden. It updates only its own chat and leaves the visible view and focus alone.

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
- Show messages oldest to newest. Follow new content only when the reader is near the bottom or explicitly sends a new question. If they scroll up, hold the visible message and offset as content arrives. Show **Jump to Latest** just above the composer while new content is below it. Background streaming never moves keyboard focus.

## Compose and send

| Input | Behavior |
| --- | --- |
| Enter or Return in the composer | Send the question when ready and it contains non-whitespace text. Preserve its line breaks. An active input method gets the key first to commit composition. |
| Shift–Enter or Shift–Return | Insert a newline. Pasted multiline text remains a draft. |
| **Send** | Same action as Enter. Disable it for a blank draft or while a response is in flight. |
| **Stop** | Appears in the Send position for an active request. Stops updates to that reply and requests cancellation. Keep the submitted question and any currently valid evidence. |

After sending, append the user message immediately, clear the composer and keep focus there so the owner can draft the next question while Ask works. Allow one active request per chat. A stopped or failed reply has a local **Retry** action when another explicit request is appropriate. Retrying an uncertain call follows the existing attempt reconciliation rules. A queued response can never overwrite another message.

Use one in-memory conversation per open library. Follow-ups such as “What about videos?” may reuse explicit, verified referents from recent turns in the same account scope. Start fresh context after an account change, **New Chat**, or library change. If a referent could mean more than one event or item, ask which one. Keep each question separately scoped and budgeted. [Chat context and delivery](milestone-22-ask-architecture.md#chat-context-and-delivery)

## Reasoning, streaming and evidence

- Begin the assistant message immediately with a compact **Reasoning** disclosure and concrete activity such as “Finding matching items…”, “Checking the event and place…” or “Verifying photo evidence…”. While running, show the latest meaningful stage in the disclosure header. Leave the body collapsed by default and honor the user's toggle. Keep the disclosure after completion, adjacent to its answer.
- The expanded body shows a brief, readable account of the investigation assembled from accepted actions and verified results. Include the interpreted filters, what the app checked, the relevant graph path, and any ambiguity or missing coverage. For example, “Found two events named Harbor Run. Checked the event linked to the selected video and verified its recorded location.” Use the displayed source links for the actual path and claim versions.
- Present verified answer blocks progressively when the assigned backend and reply format support it. Each visible block arrives with its citations. While a response uses an atomic structured reply, keep the live reasoning and evidence states visible and reveal the verified answer together at completion. Use the same message layout for both paths. Keep provider deltas internal to the transport and validator. [Streaming contract](milestone-22-ask-architecture.md#chat-context-and-delivery)
- Place inline evidence links next to the claims they support. After each answer, show only its deduplicated supporting media, with a thumbnail or video poster, title or capture date, and a timestamp for frame support. Wrap the previews at narrower widths. For long lists, page within that message. An exact count can link to the full scoped matching set from that turn.
- Open a citation in the same content pane using the existing media and evidence presentation. Display the cited text or observation and exact media or video timestamp. **Back to Chat** returns to the invoking message and citation focus. Esc dismisses this evidence view. If the original citation became invalid, return to the associated message or composer and explain the changed result. Keep the draft and investigation alive while the owner inspects evidence.
- Use inline states in the assistant message for clarification, unavailable backend, no matches, insufficient support, interruption, and stale evidence. For a narrow or ambiguous request, show only the unresolved filter and the next action. For an unavailable backend, offer **Open AI Task Settings** when configuration could help. When written support is insufficient, preserve the verified media under the same message. Keep tentative paths clearly labeled.

The design uses dark desktop Qt controls, progressive disclosure, contextual progress messages, and predictable focus. [Apple HIG Layout](https://developer.apple.com/design/human-interface-guidelines/layout) · [Generative AI](https://developer.apple.com/design/human-interface-guidelines/generative-ai) · [Focus and selection](https://developer.apple.com/design/human-interface-guidelines/focus-and-selection)

## Acceptance walkthrough

- [ ] Open Search and alternate the two icon buttons. Confirm saved-text search, similarity, account filtering, selection and list scroll are preserved. Return to Ask with a draft and existing messages in place.
- [ ] Confirm the composer stays above the bottom pane, wraps and scrolls correctly, and keeps input focus after Send. Check Enter, Shift–Enter and input-method composition according to the project test scope.
- [ ] Stream a fixture reply and exercise the terminal-only fallback. Check that Reasoning stays with its turn, accepted answer blocks carry citations, older messages stay anchored during updates, and **Jump to Latest** restores following.
- [ ] Open a cited video frame and return to the same position. Change or remove the source during delivery and verify the message updates without showing stale evidence.
- [ ] Stop a reply, switch views during another, and change account before a follow-up. Verify delivery and context stay bound to the intended chat, scope and turn.
- [ ] Verify the planned layout in the dark macOS app at 1500 × 900 and a wider size, with the bottom pane collapsed and expanded. Apply the project's existing [test exemptions](../contribution-guide.md#test-scope-by-milestone).
