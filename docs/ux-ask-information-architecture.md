# Ask information architecture

Status: Active

Ask is the Search chat view for asking questions about the open photo library and inspecting the evidence behind each answer. The [Ask GUI specification](ux-ask-gui.md) defines the layout, controls and streaming behavior.

## Navigation and workspace

Open **Search → Ask** from the navigation sidebar and the secondary [Search view bar](ux-information-architecture.md#search-views). The **Ask a question** command selects Ask and focuses the composer. The other view in the bar is [Basic Search](ux-basic-search-information-architecture.md), which retains its own query, selection, list position and account scope.

```text
Search → Ask
├── Content pane
│   ├── Header
│   │   ├── Account scope
│   │   └── New Chat
│   ├── Transcript
│   │   ├── User message and its account scope
│   │   └── Ask reply
│   │       ├── Reasoning and progress
│   │       ├── Answer, clarification or status
│   │       └── Citations and supporting media
│   └── Composer
│       └── Optional media reference
└── Citation detail (temporarily replaces the chat in the content pane)
```

Ask uses the content pane and hides the list pane. The application toolbar and the full-width **Activity**, **Jobs**, and **Problems** bottom pane remain part of the main window. Supporting media belong to the reply that used them and appear within the transcript. From a single selected result in Basic Search, **Ask about this item** opens Ask with an explicit media reference in its composer. Verify the item belongs to Ask’s current effective account scope before attaching it. If the scopes differ, offer to switch to an eligible account or All accounts with the owner’s explicit choice. Preserve the draft and show the reference until it is removed or sent. A follow-up can refer to the same verified item without attaching it again.

## Chat and turns

- Keep one in-memory conversation per open library. It holds the account selector, composer draft, transcript position, and an ordered sequence of questions and replies. Returning from Basic Search restores the chat. A reply may complete while Ask is hidden and updates only its own turn.
- Bind each question and reply to the account scope at send time. An account change applies to the next question and starts a fresh context boundary. Earlier messages retain their own scope and results. Verified referents from recent turns can resolve a follow-up in the same scope. Ask requests clarification when more than one referent remains plausible. A follow-up can fill an unresolved slot with an app-resolved choice or a new message; run a new request under the current scope. Map the resolved intent and citation anchors to the new turn instead of reusing raw assistant prose.
- Each question has one corresponding reply that can hold progress, reasoning, verified answer text, a clarification request, or a recovery state. An answer may cite multiple facts or graph relationships. When written support is insufficient, the same reply can still contain verified supporting media.
- **New Chat** clears the current conversation after confirmation when there is a draft or message and supersedes any pending reply. Changing libraries starts a fresh chat. [Chat context and delivery](archive/phase-1/milestone-22-ask-architecture.md#chat-context-and-delivery)

## Evidence navigation

A citation opens the exact saved source in a temporary detail view within Ask. The detail contains the relevant media preview and source text, observation, or video frame timestamp. **Back to Chat** returns to the originating turn with the draft and transcript position intact. If the item or cited version is unavailable, the relevant turn shows its changed evidence state. Revalidation also covers changes to the overall matched set, including newly added matches.

Supporting media are grouped by reply. A verified aggregate can link to its scoped matching set. A media card or citation belongs to its original question even after the owner changes the account selector. [M22 scope and acceptance](archive/phase-1/milestone-22-ask-overview.md)
