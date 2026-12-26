# P2-M21 — Web Research Architecture

Status: Done

Analyze gains two optional steps between reading a photo's text and publishing: up to two searches, then one AI request that reads the results. Everything is still published in one commit per item.

[Overview](milestone-21-web-research-overview.md) · [Execution plan](milestone-21-web-research-execution-plan.md) · [Provider research](milestone-21-web-search-providers-research.md)

## Approaches

| Approach | Trade-off |
| --- | --- |
| **Fixed steps (chosen).** The normal extraction reply also names up to two lookups. The app searches, then sends one request with the results. | At most one more AI call per item. Reuses the state that repair already saves. A second search can't depend on the first one's result. |
| Open-ended loop, as in the earlier plan. The model asks for one operation at a time until it is done. | Can follow a chain of clues, but needs an AI call per step and a saved checkpoint for each turn. |
| A separate research job after Analyze. | Leaves Analyze alone, but adds a job type, setup and history, and publishes each item twice. |

## What a search can add

| Kind | Saved as | Evidence it needs |
| --- | --- | --- |
| Confirmed name | `depicts` / `thing`, for example "Game Boy" | A label such as "DMG-01" in the item's own text, and a web excerpt with both the label and the name. The lookup must have asked to `identify` that label, and the label must contain a digit and not be part of the text behind a **people** finding, so that a page never names a person. A description such as "museum in Paris" isn't a name. |
| Place link | `located_in` / `place` (new) | A subject from a supported thing or `taken_at` finding, and an excerpt with both the subject and the place. |
| Maker link | `made_by` / `thing` (new) | A subject from a supported thing finding, and an excerpt with both the subject and the maker. A lookup must have asked to `identify` the subject or for its `maker`, or the web confirmed its name. |
| Background note | A link from the subject's finding to the excerpt. Not a triple. | An excerpt that contains the subject. At most one note per subject. |

- **One rule covers all four.** The item's own text must contain the subject or label, and one sentence of the excerpt must contain that same text and the new value, word for word. Ignore case, and treat straight and curly apostrophes as equal, because sources write names like "Musée d'Orsay" both ways. A nearby photo alone isn't enough. Names found on the web aren't offered as context for other photos. This extends `finding` in [evidence.rs](../../../crates/domain/src/evidence.rs), which today requires the value in every cited passage.
- The subject of a maker link can be a name confirmed in the same reply.
- The shared text shows that the two names appear together, and the model judges how they relate. Web findings are therefore provisional.
- The web never supports `taken_at`, `taken_during`, `took_place_at`, `captured_on` or any `people` finding. A museum's address doesn't place a photo of its poster.
- Things and makers use the shared value nodes that corroborated things use today, so photos of the same subject connect. Places stay separate for each finding, as they do now, because many places share a name.
- `made_by` uses the kind `thing`, so a company shown on a logo and the same company as a maker can connect. A named creator is stored as the maker of a work, never as a person shown.

## Steps for one item

1. **Extract.** Send the current request. When web search is on, add a prompt section that lets the reply list up to two `lookups`. Each has an input number, a `term` copied from the item's own text, an optional `context` copied from any supplied text, and a question: `identify`, `place`, `maker` or `background`. Repair works as it does today.
2. **Search.** Rust validates each lookup and builds the query. A saved result answers it for free. Otherwise search Tavily, or Wikipedia under the [fallback rules](#fallback-to-wikipedia).
3. **Read.** Send one request with the item's text, its verified findings and the excerpts as numbered inputs. It returns only web findings and notes. Drop any that fail validation. This step has no repair and is sent once.
4. **Publish.** Combine the verified findings of both replies and publish them once with `publish_findings`.

Skip steps 2 and 3 when there are no valid lookups. Skip step 3 when every lookup came back empty or was skipped. If step 3 fails, publish the findings of step 1.

**Saved state.** After step 1, keep the reply, its attempt ID and the lookups on the task and make the task ready again. `request_repair` in [analysis.rs](../../../crates/library/src/analysis.rs) already does this, and `verified_fallback` already publishes an earlier reply. Reset `attempts` when the step changes, so extraction, reading and each service that a lookup tries have their own. `attempt_serial` keeps attempt IDs unique. The saved state belongs to one input signature, so changed text discards it. The signature leaves out the names found in nearby photos, because the same job replaces them, and nothing can cite them.

## Queries

- For Tavily, build the query from `term`, then `context`, then a fixed English word for the question: none for `identify` and `background`, "location" for `place`, "manufacturer" for `maker`.
- For Wikipedia, send only `term` as a quoted phrase, without any quotation marks inside it. Extra words narrow its results, and quoting keeps text from a photo from acting as a search operator.
- The model never writes the query. Limit it to 200 bytes.
- Reject a lookup whose text isn't an exact copy, or that contains an account address or label, an email address, a URL, a path, the item's file name or a pair of coordinates. `redact` in [ask.rs](../../../crates/domain/src/ask.rs) already finds account and email addresses, URLs and absolute paths, so add the other two. A rejected lookup is dropped, and the item continues.
- Names of people are allowed as search terms.
- The prompt asks for lookups only for a distinctive name, label or model, and none for generic scenes.

## Dispatch and accounting

Replace the `Call::Search(String)` placeholder in [tasks.rs](../../../crates/domain/src/jobs/tasks.rs) and keep the one dispatch path. These parts of today's code would break:

| Today | Change |
| --- | --- |
| `Reply::Unknown` sends a search again. | Settle it as used. Never repeat it on Tavily. Try Wikipedia instead. |
| A refused call fails the task. | A refused Tavily search moves its lookup to Wikipedia. |
| `analysis::retain` drops a reply without the input signature and marks the task obsolete. | Give search replies the signature, and store them as results instead of as an extraction reply. |
| `publish` treats every Analyze result as extraction output. | Choose the handling from the saved step. |
| The **Sleep interval** follows every sent call. | Skip it after a search. It paces AI backends. |

- **One search at a time.** Hold a process-wide lock from the check for a saved result until the search settles, as the Geoapify adapter does. Parallel workers that need the same lookup then find it saved. Only one job runs at a time, so this is enough. Raise it only if searches slow a job measurably.
- **Cap.** Count the item's lookups in its saved state, whichever service answered. Every request sent uses a unit, including a retry and a fallback.
- **At the call limit**, park the item with its saved state, finish work that needs no metered call, and stop as today. After a restart, an unsettled search counts as used, and its lookup continues on Wikipedia.

The job saves whether web search was on when it first runs, as it does for the AI profile. Each saved result names its service and request version. Turning web search off stops further searches at once, and the remaining items finish without them.

## Fallback to Wikipedia

| Tavily | What happens |
| --- | --- |
| Answers, with or without results | Save the answer. An empty one is valid and doesn't fall back. |
| No key, or 401, 432 or 433 (key refused, plan or spending limit) | Use Wikipedia for the rest of the run. Resume tries Tavily again. |
| 429 (busy) | Use Wikipedia until `Retry-After` has passed, or for 60 seconds without one. |
| Server error, timeout or unreadable reply | Use Wikipedia for this lookup. The search may have been charged, so the job never sends it to Tavily again, for any item. |

- Don't retry on Tavily. The fallback is faster and costs no money.
- Wikipedia requests only read, so they are safe to repeat. After a 429, a server error or a timeout, wait for `Retry-After`, or 5 seconds without one, and try again within three attempts. Don't wait longer than 60 seconds.
- If Wikipedia doesn't answer either, park the item, finish the rest, and stop with one new wait reason, **Web search unavailable**. The owner can resume, or turn web search off to finish without it.
- A Wikipedia reply over the size limit counts as an empty answer, because asking again returns the same reply and the service is up.
- Progress says when a job is using Wikipedia, and why.
- **Saved results.** Look for a saved Tavily result first, then one from Wikipedia that has results. Reuse an empty Wikipedia result only while Tavily can't be used. Case, spacing and the style of apostrophes don't make a new query.
- AI backends still never switch on their own. This fallback applies only to web search.

## Service adapters

- Add a `web` module with both services to [agr-places](../../../crates/places/src/lib.rs), which already has a hardened HTTPS client on the system libcurl, a key lookup and scripted test transports. This needs no new crate or dependency. Extend its transport from GET to a JSON POST with a header, and update the crate's description and its row in the [architecture](../../software-architecture.md).
- `agr-workflows` routes `Call::Search` to it and every other call to the AI service.
- **Tavily.** Send the [request in the research](milestone-21-web-search-providers-research.md#tavily-search): `basic` depth, five results, one passage per source, no generated answer, raw page content or images. One passage per source keeps each excerpt continuous.
- **Wikipedia.** Send one GET with the [request in the research](milestone-21-web-search-providers-research.md#wikipedia), which returns the introductions of up to five articles as plain text. Choose the edition from the term's script: Korean for Hangul, Japanese for kana, Chinese for Han characters alone, and English for the rest. Leave out disambiguation pages. When a page is titled with the term and a qualifier, as in "Springfield, Ohio", the name has several meanings, so treat the answer as empty. Keep it for a term of several words that also has a page with the plain title, such as "CN Tower".
- Limits for both: 3 seconds to connect, 15 in total, a 64 KB reply and 2 KB per excerpt. Follow no redirects. Keep only results with an HTTPS address, a title and an excerpt.
- Read the Tavily key from `TAVILY_API_KEY`, then from `config.backend.tavily.api_key` in the private configuration file. Send it only in Tavily's authorization header.
- Identify the app to Wikipedia with its name, version and public repository address. Send no email address, cookie or account detail.
- Treat excerpts as untrusted text. They reach the model only as numbered evidence, and every claim passes the same validation whatever they say.

Don't record searches in the seven-day AI history. The reading request already contains the excerpts. Keep queries and excerpts out of the app log.

## Records

Schema 18 adds two kinds of node, with unique keys and an index on expiry.

| Record | Content |
| --- | --- |
| `AGRWebLookup` | Digest of service, request version and normalized query. Found or empty, time and expiry. The query itself is not saved, because its context can come from a nearby photo that is removed later. Linked in order to its findings, and to each item that used it. |
| `AGRWebFinding` | Immutable title, address, excerpt, their size in bytes, service and time retrieved. |

- A claim cites a finding through `AGR_CITES_WEB` with the exact span. Keep it apart from `AGR_CITES`, whose readers expect a photo or video at the other end. A note is an `AGR_WEB_NOTE` from the subject's claim, so it disappears with that claim.
- An expired lookup is searched again on the next analysis. Findings that a claim still cites keep their original date.
- **Cleanup.** When an Analyze job finishes, delete expired lookups and findings that nothing cites, in bounded batches. Removing an item deletes its link to each lookup, then any lookup and finding that no other item or claim uses.
- No size limit is planned. At 100,000 items with 10% searched, about 10,000 to 20,000 lookups hold roughly 50 to 100 MB.
- `invalidate` and `purge` in `analysis.rs` retire claims that depend on an event. Extend both to claims whose subject is a thing or a place, so a removed or corrected subject takes its place and maker links with it. Undoing a review that did this brings the links back with the subject. A subject that a review or the owner keeps under the same name, or marks as a separate occurrence, keeps its links. A label and the name that the web confirmed for it are corrected separately, but a removed or corrected label gains no name.
- A canonical merge restarts an unfinished item from step 1. Its searches are already saved, so they cost nothing again.

## Readers

| Area | Change |
| --- | --- |
| Owner corrections | `corrections.rs` and `CorrectionNewClaim.qml` allow a subject only for `took_place_at`. Allow it for both new types. An owner's correction always wins. |
| Browse | Show the source title, excerpt, address and date with a finding, and notes beside their subject. Open an address with the confirmation in [BrowseDetails.qml](../../../qml/BrowseDetails.qml). Show "Wikipedia, CC BY-SA 4.0" with links to the article and the licence on Wikipedia excerpts, here and in Traverse. Render all web text as plain text. |
| Traverse | Add both types to `graph-labels.js` and its filters, and web excerpts to the **Evidence** tab. |
| Ask | Add both types to the plan and answer prompts. "Photos of things in Paris" follows subject and place link, and also finds a place saved as "Paris, France". Word the answer as what is shown and where that thing is, never as where the photo was taken. Ask doesn't use notes. |
| Status | Count current `ai` and `review` triples that have an `AGR_CITES_WEB` link, once per item and triple. Remove the "planned for M21" texts. |
| Review | Supply the cited excerpts, and judge web findings against them instead of the image. Keep the citations when a finding stays. Send Review calls without permission to read files or run commands, because they can hold web text. The prompt changes, so measure the [labeled set](../../phase-2/milestone-24-review-execution-plan.md#stage-1-evidence) again. |
| Themes and Search | No change. Confirmed names appear in Themes as things. Search matches place and maker values like any other finding. |

## Settings and Analyze

```text
Web search
[ On/Off ]  Search the web during Analyze
Tavily      Key found
Wikipedia   Used when Tavily isn't available                  [ Test ]

Sends short search text taken from your photos' saved descriptions,
which can include people's names. Tavily may use it to improve its
services.
```

- Off by default. Without a Tavily key, say that searches use Wikipedia and where to put a key. While the Analyze backend may read files or run commands, disable the switch and say why.
- **Test** sends one fixed public search to each service, outside any job, and shows both results. Say that it uses one Tavily search. Drop a result that arrives after the key or the switch changed.
- The **Cache** card, which the owner requested on 2026-12-25, shows the size of the saved text, the number of saved searches and the folder of the library's Neo4j database. The full path wraps and can be selected. Say that the folder holds the whole library, because deleting it would delete more than the cache.
- **Clear cache…** asks for confirmation, with **Keep cache** as the safe default. It deletes every saved lookup in batches, except those with findings that an unfinished item still has to read. Findings that a claim cites stay. A dialog shows the progress and closes when the work ends.
- Analyze setup shows whether web search is on, and "up to 2 lookups and 1 more AI call per item" beside the minimum estimate. Progress uses the existing counts and reasons.
- Store the switch with the other SQLite preferences.

Follow the [Settings layout](../../ux-settings-information-architecture.md#settings-window-layout) and the [GUI specification](../../ux-gui.md#settings).

## Related milestones

- **P2-M24** closes its web evidence check with this milestone.
- **P2-M25** starts Analyze jobs automatically. They follow the same switch, so its setup must show it.
- **P2-M27** treats cited findings as evidence that a restore must keep. Lookups can be fetched again.
