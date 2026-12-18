# P1-M17 — Photo Search Architecture

Status: Planned

Replace the main window's Search placeholder with a read-only search over the verified Neo4j library. The Rust core owns query rules and paging. The desktop worker reads current library data and delivers pages and selection details through queued CXX-Qt calls.

## Search contract

- Search the effective title, current generated description, imported sidecar captions, and values of effective claims attached to the item. Use the existing Browse title precedence and current generated-text pointers. Read place names from those same text sources, including effective place findings. Keep account labels, filenames, coordinates, evidence quotes, and superseded text outside the search corpus.
- Match the current canonical record and use its account copies for eligibility. With an account selected, use imported captions from that account's source observations. Shared titles, descriptions, and findings stay eligible. With **All accounts**, use captions from all current copies. Include each media ID once.
- Trim input and collect distinct case-insensitive Unicode terms from letter and digit runs, retaining combining marks. Match Latin terms at word boundaries. Match a literal run of Han characters within saved text so a label can be found in a Chinese sentence. Implement common English singular and plural matching in the core with regular endings and an explicit irregular table covering `woman/women` and `man/men`. Use the same term variants in matching and ranking. Each distinct term must match somewhere on the item. Blank or punctuation-only input returns the initial prompt. Limit input to 256 characters and 16 distinct terms, and show guidance if the query exceeds either bound.
- Compare results by number of distinct query terms matched in the title, then the number matched in the current description, both descending. Break remaining ties by capture instant descending, with missing instants last, then by canonical ID ascending. A term found only in a caption or effective finding still contributes to eligibility.

## Library reader and paging

- Extend the core search contract for canonical string media IDs, normalized query terms, an optional account ID, the rank and capture-time cursor, and the library revision. Return compact result rows with the existing Browse row fields and an optional next cursor. Keep synthetic preview data usable through its existing entry point.
- Implement a read-only, parameterized query on the verified library binding. Filter canonical items and account membership first. Read the existing title, description, source observation, and effective claim links. Apply the term predicates and ranking in Neo4j, with escaped term patterns passed as parameters. Select 48 rows plus one lookahead and return only the projected page. Use the full rank tuple as a continuation predicate. Query committed data directly through the existing store, using the existing schema and dependencies.
- Tie each cursor to its normalized query, account, and library revision. Discard queued replies for an older request or library session. Use the shared visible-library revision and Browse's read checks. Clear old pages and reload page one on a stale cursor or when a visible library change invalidates the results. Retain selected IDs that remain present in the refreshed results. Clear selection and previews when the library binding changes. Keep raw queries and matched text out of diagnostic logs.

## Desktop delivery

- Mount **Find photos** in the main window using the shared list and content panes. Enable **Find photos** in the application menu and route Command–F to Search and the query field when the library is ready. Submit with Return or **Search**. Changing the account reruns the last submitted query, and leaving Search preserves its query and results during the library session.
- Place account filtering and pageable results in the list pane. Show the selected item's private preview on the left and its title, Findings, and Metadata on the right. Reuse Browse's selection detail reads, thumbnail loading, and removal confirmation. Implement the specified list selection behavior and selection count. Feature actions become available when their scheduled destinations support them. One canonical item supplies one row, including a video with a Browse poster.
- Give separate feedback for an unsubmitted query, empty library, no matches, loading, and query failure. Offer **Retry** for a failed read. Keep results loaded during next-page requests and preserve them if that request fails. A later submission or filter change replaces the old request and resets pagination.

## Validation

Cover normalization, inflections, conjunctive matching, field ranking, and paging in Rust. Use a synthetic disposable Neo4j fixture to verify the actual query against current and superseded text, effective and retired claims, account-specific captions, missing capture times, merged copies, removals, and a revision change between pages. Inspect the query plan for bounded response size and record query timing on synthetic data. Leave full-size live timing under the existing P1-M64 test exemption.

Run the app's Search route through the Qt Quick and native macOS checks. Use the [owner comparison and completion checklist](milestone-17-photo-search-overview.md#completion-checklist) for acceptance.
