# Software architecture

Status: Active

The application runs on [the owner's Mac](../AGENTS.md#decided--ask-before-changing). One Rust core manages the initial Takeout import, incremental viewer updates and the evidence behind each answer. Qt Quick displays bounded views of the same library in two independent orders.

## Runtime boundaries

Use one Cargo workspace with two crates. The framework-independent core library contains domain rules and application use cases. The desktop executable contains the Qt bridge, concrete adapters and startup wiring, and depends on the core. The [P1-M3 workspace plan](phase-1/milestone-03-scaffolding-architecture.md#build-and-startup) defines both packages and how to build and test the core independently.

```mermaid
flowchart LR
    Root[Desktop startup] --> Qt[Qt and QML bridge]
    Root --> Infra[Neo4j, Takeout, viewer and provider adapters]
    Root --> App[Application use cases and ports]
    Qt --> App
    Infra --> App
    App --> Domain[Domain rules and types]
```

Arrows show source dependencies. At runtime a use case calls an adapter through a port defined by the application. Startup connects those ports to concrete implementations.

| Layer | Owns | Examples |
|---|---|---|
| Domain | Values, invariants and deterministic decisions | Source identity, timeline link rules, claim authority, call allowance and attempt transitions. |
| Application | Use-case inputs and outputs, sequencing, and contracts for external operations | Import a timeline step, run an analysis job, correct a claim, search media and answer a question. |
| Adapters | Translation and integration mechanics | Decode viewer messages, map storage rows, issue parameterized queries, parse provider replies, and deliver Qt model updates. |
| Composition root | Configuration and lifecycle of concrete dependencies | Open the library, construct use cases, start workers, register Qt models and coordinate shutdown. |

Use feature modules inside the core for import, evidence and claims, allowance, and retrieval. Keep rules next to the types they protect. Use concrete types and functions for pure rules and define a trait when a use case needs an external capability. Name operations for the result they produce, such as `commit_timeline_step`, `correct_claim` and `search_media`. Use distinct types for media IDs, import IDs, revisions and attempt IDs where mixing them could admit a stale or misdirected update. Keep dependencies explicit in constructors or function arguments. Translate expected failures into typed outcomes such as `SourceUnavailable`, `StaleRevision` and `LimitReached`. Qt turns those outcomes into user-facing messages.

### Use cases and ports

The signatures below describe the boundary. Exact Rust names and types can be refined as each feature is implemented.

| Use case | Typed input and result | External ports and guarantees |
|---|---|---|
| Manage import | Source account, start parameters or existing import ID, and action → checkpoint and state | Takeout source verifies export identity against the selected binding. Viewer source verifies position and account. Import store changes lifecycle state and generation together. |
| Import Takeout batch | Import ID, generation and export cursor → committed batch or interruption | Takeout adapter streams entries and sidecar observations. Import store atomically applies media, source mappings, metadata, jobs and checkpoint. |
| Apply viewer update | Import ID, generation, step and expected item → committed step or interruption | Viewer source returns a verified observation. Import store reconciles it with existing media and atomically applies metadata, timeline and checkpoint changes. |
| Reconcile account movement | Source account, destination import and selected candidate pairs → review page or confirmed move or copy | Library queries find candidate pairs across accounts. The storage port checks revisions and records owner decisions in bounded, replayable batches. |
| Run analysis job | Job ID and expected inputs → published result, wait reason or failure | Input reader supplies a verified rendition or frame. Separate model, encoder and search ports return data. Work store leases jobs and manages dispatch attempts. Library writes commit generated text and enqueue extraction, then publish validated claims against current revisions. |
| Correct or remove | Target ID and expected revision, plus the owner's change for a correction → commit receipt or conflict | Claim and media write operations commit the change with dependent invalidations. Asset cleanup follows the commit. |
| Search or expand | Account filter, filter or selected ID, order and cursor → bounded page, reasons and revision | Library queries return current facts, source accounts, evidence and order coverage. Similarity queries return candidates and index coverage within the requested account scope. |
| Answer question | Question, account scope and request ID → answer with current citations, or evidence page | Library queries supply matching evidence within the scope. The answer port proposes a typed query plan, then a draft from the matching evidence. The use case validates both and rechecks the matching set. Paid calls follow the [dispatch rules](#dispatch-and-publication-are-separate-operations). |

Use one Neo4j adapter to implement the storage ports. Define their methods around complete reads or atomic writes so a use case cannot accidentally split a checkpoint update or correction across commits. For rules that depend on current persisted state, the adapter reads the relevant state under the write lock and invokes the core's decision function inside the transaction. For example, the timeline adapter can check reachability in the graph while the core decides whether that observation permits a link. Keep queries, transaction handles and filesystem paths in adapters. Pass typed observations, revisions, evidence references and outcomes through the core. QML view state belongs to the Qt bridge.

### Execution and delivery

The application owns the sequence of each use case and the rules for retry, cancellation and publication. The desktop layer supplies worker execution. Import navigation and revision-sensitive commits each have a single serial path per library. Local image work and provider requests use bounded concurrency. Workers return typed results through the use cases. Each result passes the same revision checks regardless of which adapter produced it.

Keep the view request ID separate from the import run and the library revision. A new selection cancels obsolete page requests while import continues. On the Qt thread, route one viewer request through the signed-in profile, correlate every callback and queue the result to Rust. Keep image conversion, inference, graph queries, layout and writes off that thread. Queue bounded model updates back to the object's thread. Discard results for closed receivers or superseded requests. A newer library revision alone does not invalidate a page.

Follow [the bu and CXX-Qt integration findings](archive/research/p1-m1/local-ai-and-qt.md#r7-qt-integration-on-the-current-mac) for startup and queued delivery. Page thumbnail rows by stable ID with bounded decoding and reset recycled delegates. Start exploration with one neighborhood, show remaining counts by relation and expand by cursor. Preserve selection by ID. Cursors follow the [paging rules](#independent-library-orders). For presentation, see the [UX terms](ux-terms.md) and [main window layout](ux-information-architecture.md#main-window-layout).

### Trust boundaries

Other accounts on the Mac, imported files, viewer pages, web results and model output are untrusted. The owner's account and the installed applications it runs are trusted.

| Boundary | Rule |
|---|---|
| Other local accounts | Keep the library, thumbnails, browser profile and cache, logs and backups in directories only the owner's account can open. Create new files with owner-only access. Loopback and disk encryption do not separate accounts on a running Mac. [Local library](#local-library) |
| Takeout exports and media | Read archive entries as streams and never use an entry name as an output path. Reject links and paths outside a selected folder. Limit entry count, expanded bytes, sidecar size and nesting. Check pixel dimensions, duration and frame count before a full decode. Record a rejected entry and continue. |
| Signed-in viewer | Allow top-level navigation only to Google Photos and the sign-in origins confirmed during live testing with the owner's accounts. Deny downloads, new windows and device permissions. Keep remote debugging off. Run page scripts in an isolated world, check the origin before each request and validate every reply as untrusted input. Fetch media with the session only from allowed Google media origins over HTTPS, without redirects. Never load web findings in this profile. |
| Displayed text | Show captions, metadata, page titles and model output as `Text.PlainText`. Qt's default format [can load remote images](https://doc.qt.io/qt-6/qml-qtquick-text.html). Open a web finding in the system browser after an owner click, and only for `http` and `https` URLs. |
| Agents and providers | Untrusted text can influence any model that reads it. Limit what that model can read, call and send, as described in [analysis](#analysis-and-publication). |
| Credentials | Keep the database password and provider keys in the OS credential store. Send each one only to its configured endpoint. Remote endpoints require HTTPS with certificate checks. |

## Import and recovery

### Source accounts

Keep one local library with an account record for each Google account. Give each account a stable local ID and an owner-facing label. Bind viewer sessions using verified account identity when the viewer exposes it. Keep the identity check in the viewer adapter and pass the verified local account ID to the use case. Store labels and any verified identity reference as private metadata. A browser profile, account picker position or display name alone cannot identify a session account. If the account is unclear, pause viewer work and ask the owner to confirm the session.

Attach a required source account ID to each media record and import. Scope Takeout keys by account, export and entry. Scope viewer keys by account and opaque item ID. Make every checkpoint, callback and job carry its account context so the commit can check it. Keep account-specific media records even when two accounts contain identical bytes. This preserves their separate metadata, corrections and viewer positions. Shared graph concepts can reference items from either account. Keep account labels and sign-in details local unless the owner explicitly includes them in a request.

### First import from Google Takeout

Bind the owner-selected export to its source account before ingesting any entries. Record that binding as owner-supplied provenance, and surface a conflict if available export evidence identifies a different account. The Takeout adapter streams media entries and matched JSON sidecars in bounded batches. Preserve embedded and sidecar dates, locations and descriptions as separate observations with provenance. Associate a sidecar only when its match is unambiguous. Import usable media even when sidecars are absent or malformed. Record skipped and ambiguous records so they can be revisited. Read full-size media from the export as needed and retain thumbnails and derived data in the library.

Use a reproducible export identity and an entry cursor. A resumed import verifies the same account binding and export, then replays from the last committed batch. A batch commits media, source keys, capture times, jobs and its cursor together. Replaying a batch preserves local IDs and reuses identical work. Mark that account's initial import complete after committing the final batch and recording unresolved entries. Initial browsing can use capture date and time as records arrive. Google Photos order becomes available as viewer links are observed. [Takeout research](archive/research/p1-m1/timeline-and-scale.md#google-takeout-and-viewing-order)

### Incremental changes from the web viewer

After the Takeout import, start each incremental pass from the owner's open item. The pass updates the visited portion of the library. Changes outside that range become available when a later pass visits them. A pass can stop at a familiar item by owner action. A familiar item alone establishes neither the completeness of the pass nor whether later parts of the timeline changed.

Keep session secrets in the browser profile. Reconcile only within the verified session account. Use an existing verified mapping first. With no mapping, look for a unique candidate with corroborating metadata and identity evidence. Names, dates or matching bytes alone are insufficient. Keep ambiguous matches separate and preserve the observation for review. Create a media record for a new viewer item. A verified match adds observations or rendition updates to the existing record and keeps owner corrections. Queue enrichment again only when a job's inputs change. [Viewer access](archive/research/p1-m1/google-photos.md#what-worked-in-bu)

1. Start a run at the open photo after verifying the main timeline. Commit the first item without creating or altering its predecessor. Issue Next with the run generation, step number and expected current ID.
2. Accept a step only if the viewer confirms the same account, context, origin item and stable destination. Commit source mappings, observations, effective capture-time changes, viewer links, pending jobs and checkpoint together. A repeated step has no additional effect. Reject late responses from earlier generations. If the viewer switches accounts, pause and advance the run generation so pending callbacks cannot change either account.
3. If the active pair already matches, advance the checkpoint without traversing the chain. For a changed A → C, retire any other successor of A and predecessor of C. Reject a self-link or a destination already visited in this run, roll back the whole step and surface the break. If links from earlier runs still lead from C back to A, the old order is out of date. Commit the step and its retirements, hold A → C as a pending link outside the active path, show a gap and continue. Activate a pending link in the commit that breaks the old path, unless a newer observation has replaced either end. Keep displaced media and their evidence. A verified end can clear a former successor without replacement. Local removal is a separate operation.
4. Pause invalidates outstanding steps, stops dispatch for the import and preserves its checkpoint. Resume or restart after a crash requires rechecking that item and account in the main timeline. A login interruption, missing control, timeout or album route leaves order intact. If the anchor cannot be recovered, show a gap and offer a fresh start with no invented link. Stop ends navigation and rejects outstanding steps. Both Stop and a verified end retain committed records and let their pending analysis finish under the same import ID. The owner can still pause that analysis. Reconcile dispatched calls even after cancellation.

Store metadata even when incomplete. Keep raw field, origin, precision, local date and time, offset and derived instant separate. Preserve a known local date without inventing a zone. Never convert a bare instant using the Mac's zone for a capture-date filter. Validate coordinates and distinguish a displayed pin from camera GPS. Record conflicting observations and uncertain inferred fields explicitly. Separate source text, owner edits and generated prose.

Keep full-size input transient. Bound the number and bytes of in-memory previews, and slow acquisition when staging is full. Persist the thumbnail and the minimum quality each waiting job needs. After eviction or restart, use a sufficient thumbnail or reacquire the verified input from the export or viewer. Reacquisition must preserve any active viewer position. Wait for the source if unavailable. Never persist signed fetch URLs as job inputs.

### Bulk movement between accounts

Keep account-local identity reconciliation in the import use case. Separately, build cross-account candidates from newly observed destination records. The owner can narrow review to a source account and destination import. Index rendition digests for exact candidate lookup. A matching digest identifies the same bytes only when the renditions are comparable. For recompressed or edited media, use available capture time, dimensions and visual similarity as hints. Limit candidates per item and page review results. Missing inputs, multiple plausible matches and weak matches remain unresolved.

Record a confirmed move or copy as a directional relationship between two existing media IDs, with source and destination accounts, supporting observations and the owner decision. Snapshot the reviewed revisions. At commit, recheck both accounts, revisions and the decision key. Use bounded transactions with receipts so an interrupted confirmation can resume without duplicating history. Ask for individual review when a destination has competing sources or when a new decision conflicts with existing movement history.

On a confirmed move, mark the source record historical and retain its account, evidence and owner edits. On a confirmed copy, keep both records current. A destination match or skipped source item alone leaves the source record's status intact. Keep verified viewer observations account-scoped. Exclude historical records from browsing, search, similarity and answer queries by default, including counts. A filter includes them. When they are hidden from an order, show a gap where a hidden record interrupted the observed chain. Update active adjacency only from a new viewer observation, under the existing timeline rules.

Reuse derived results only when the complete job inputs match. Pixel-only embeddings can be reused for the same pixels and encoder version. Account-specific metadata, claims and owner corrections stay attached to the record they describe. The destination can show the source history through the movement link. Local cleanup must preserve any asset or derived result that a surviving record still references.

### Independent library orders

| Order | Source of truth | Updates and gaps |
|---|---|---|
| Capture date and time | The effective capture instant with provenance. Use the first available: owner correction, verified viewer observation newer than the export that explicitly establishes a changed time, associated Takeout sidecar, offset-bearing embedded metadata, any other verified viewer time. | Index comparable instants and break ties by stable media ID. Keep local-only observations with their original precision and place records lacking a comparable instant in a separate group. Recalculate placement when effective time changes. |
| Google Photos order | Verified Next edges in the main viewer timeline. Each contiguous chain is browsable in the observed direction. | Start with unverified positions after Takeout. Apply adjacency changes only from new viewer observations. Show disconnected chains as separate segments, with no asserted order between them. Show items without a verified position separately. |

Both query paths return stable media IDs with their source accounts. Capture date and time is an indexed sort, with either one account or all accounts in scope. Google Photos order traverses links within one account. A view spanning accounts can show separate timelines. The page cursor holds the account scope, the order and the last row's position. Reissue the query when the scope or order changes.

An import commits continuously, so a new library revision alone must not restart browsing. In capture order the position is the instant and media ID, which stays valid as records are added, moved or removed. In Google Photos order it is the media ID. Restart from the selected item if that record was removed or its link was retired. Mark an open view as changed when later commits affect it and let the owner refresh.

### Video evidence

A video occupies one position. Read opening frames from the Takeout file or request them from a readable, verified viewer rendition before advancing. Bound the bytes and time spent acquiring input. Decode in presentation order off the GUI thread, record actual frame offsets and input digests, and use a versioned sampling rule. Choose the count during implementation. A short clip may yield fewer frames. Release video bytes and full-size frames after processing. A retained thumbnail must identify its source frame.

Generate a video description from the samples, preserving which frames support each described observation. Use that description for triple extraction and compute visual embeddings independently from the frames. Attach each finding to its supporting frames and parent video. Group matches by video and show the supporting offsets. Limit claims to the sampled content. A blank opening or an inaccessible player cannot establish what appears later. The current `~/work/bu/qml/page-driver.js` can report a video from its poster alone. Require decoded frames for analysis. If unavailable, keep the item and a waiting job, show the reason and continue traversal.

## Local library

Connect to the owner's [separately installed Neo4j](https://neo4j.com/docs/operations-manual/current/installation/osx/) on loopback. The application neither installs nor stops it. The installed service is Community Edition 2026.11.0, checked on 2026-12-12. Community Edition has [exactly one standard database](https://neo4j.com/docs/operations-manual/current/database-administration/), so the library occupies that database and the instance is dedicated to this application. Use authenticated access with a password other than the default, and an OS credential store for secrets. Another local account can listen on the same port while the service is stopped, so confirm before sending the password that the listening process runs under the owner's account. If that cannot be confirmed, do not connect. For a stronger check, enable the [HTTPS connector](https://neo4j.com/docs/operations-manual/current/security/ssl-framework/), pin its certificate in the application and disable the plain HTTP connector. Refuse any endpoint outside loopback.

On open, check that other accounts cannot read the Neo4j data, log and certificate key files. The Homebrew installation creates its data and log files readable by every local account. If any check fails, explain the fix and suspend imports and writes. The owner applies changes to the service. Recommend [disabling file access from `LOAD CSV`](https://neo4j.com/docs/operations-manual/current/configuration/configuration-settings/) and keeping the plugin directory empty.

Then check the version, library ID, schema version, constraints and index state. With a missing or incompatible store, show the connection problem and suspend imports, writes and paid dispatch. Avoid silently creating an empty replacement. An unavailable vector index alone leaves graph operations usable.

For first use, confirm with the owner that the standard database is empty, then initialize it with a library ID, versioned schema, uniqueness constraints and indexes. Keep an existing unrecognized database untouched and ask the owner for a separate instance. Community Edition enforces [uniqueness constraints only](https://neo4j.com/docs/cypher-manual/current/schema/constraints/). Required properties, property types and relationship limits are enforced by the core rules inside the write transaction. The proposed Rust repository uses fixed, parameterized Cypher over the [single-instance Query API](https://neo4j.com/docs/query-api/current/transactions/). Keep transport replaceable. Check transaction outcomes including server errors and timeouts. Parameters cannot supply labels, relationship types or index names, so select those from fixed lists in the adapter and never build them from provider or model text. Community Edition has no restricted database roles, which leaves these rules as the only limit on what a query can do. Only the storage adapter defines queries. QML, providers and indexed content supply typed inputs.

### Records and invariants

| Record | Durable identity and links |
|---|---|
| Library, account, media and frame | The library contains account records with stable local IDs and labels. Media links to exactly one source account and carries kind, source revision and edit revision. Enforce unique scoped source keys and unique local media IDs. A frame belongs to a video and is keyed by rendition, sampling rule and offset with ordinal. |
| Account movement | Candidate pairs link source and destination media with match evidence. Confirmed records add move or copy, reviewed revisions, owner decision and originating import. Use a stable decision key for replay. A confirmed move marks the source record historical. |
| Order | Index effective capture instants with media IDs as tie breakers. A directed `NEXT` edge links media within the same account and carries observation run and step. Each endpoint has at most one active predecessor and successor. Retain displaced and pending observations outside the active path. |
| Evidence | Immutable observation, generated text span, web finding or owner input with field, span or frame, origin, time and input revision. Link generated evidence to the producing run and its inputs. |
| Generated text | Immutable description or script linked to exactly one media item, its source revision and the analysis job that produced it. See [Generated media text](#generated-media-text). |
| Claim | Stable assertion slot, subject, controlled predicate and typed value or linked entity. Each version points to evidence and its predecessor. A slot identifies a field or an individual occurrence such as the foreground boat. |
| Effective facts | Materialize only current assertions for normal reads. An effective claim links its subject to the object through the claim node, preserving occurrence and provenance. Index common date, place and subject filters. |
| Embedding | One vector per input revision, encoder and preprocessing version. Link to media or frame and store dimensions, metric, source account ID and a current flag. Label by encoder version. Only current compatible embeddings are eligible for search. |
| Removal marker | Source account and scoped source keys of a removed item, unique per key. It holds no metadata, evidence or image data. |
| Work | Import ID, account ID, generation, checkpoint, limit, job, dispatch attempt and commit receipt. Enforce uniqueness for replay keys. Persist settings references separately from credentials. |

For example, the triple `P17 depicts Kayak` can be inspected through these links.

```text
P17 ──CURRENT_CLAIM──▶ C1 (slot = boat 1, predicate = depicts) ──OBJECT──▶ Kayak
                       └──SUPPORTED_BY──▶ caption span ──FROM──▶ description run
```

Correcting boat 1 creates C2 with the same slot, a link to Canoe and the owner edit as support. Move the current link to C2 and link C2 to C1 as its predecessor. A second boat keeps an independent slot even if both objects initially linked to Kayak.

### Generated media text

Store the full validated text as a property of a `GeneratedText` node in Neo4j. Use one node for the description and a separate node for any script emitted as an item-level result. Link each node to its media item and producing analysis job. Record the text kind, language, creation time, media source revision, model and provider versions, and prompt and output schema versions. Record the verified image input digest for a photo and the input frame IDs for a video. Keep generated text distinct from imported descriptions and owner edits.

Enforce a unique result key for each media ID, producing job ID and text kind. Under the library write lock, check the job lease and expected revisions, store the text nodes, update the current description and script references, and enqueue extraction for the committed description ID in the same transaction. A replay returns the existing result. When a run replaces the current text, keep previous versions for evidence history and invalidate results that depend on the superseded description. Owner corrections retain their precedence. A removal deletes generated text for that item, including superseded versions and their evidence links.

For each extracted claim, store a span in the immutable description and link any supporting video frames so readers can recover the quoted text and actual offsets. Define spans as UTF-8 byte ranges and validate the boundaries before publication. Check that the extraction job still references the current description at commit. **Findings** reads the saved text for the selected item. Evidence inspection reads the specific version cited by the claim. Render the text as plain text.

### Writes and recovery

- Use one Rust writer per library. Open an explicit [transaction](https://neo4j.com/docs/query-api/current/transactions/) and write to the library node first, which takes its write lock before any precondition is read. Then check the command key and expected revisions, then commit changes with a receipt and any follow-up jobs. Increment the visible revision for query-affecting changes. Keep external requests outside transactions. The server rolls back an explicit transaction left idle, after 60 seconds by default. Treat expiry as an uncommitted command and retry it from the start. On a lost commit reply, reacquire the lock and check the receipt before replay.
- Neo4j defaults to [read committed](https://neo4j.com/docs/operations-manual/current/database-internals/concurrent-data-access/). Assemble a page in one query where possible. Otherwise recheck the revisions of the returned items and reread only those that changed. A page can still reflect commits made while it was read, so recheck that returned timeline links are active. For long answers track the selected evidence versions and recheck the matching set before display. Send invalidations after commit. On reconnect discard old cursors and reload.
- Write immutable thumbnail files under private local storage, flush and rename them before committing references. Serialize cleanup with publication. A crash before commit can leave an orphan. Reconcile references on open, collect unreferenced files and queue repairs for missing ones. Keep credentials, image content, signed URLs, private prompts, captions, locations and search queries out of logs.
- On owner removal, invalidate jobs, unlink adjacent edges without bridging the gap and remove private claims, evidence, frames, embeddings, thumbnail references, cached answers, crop and image lookup results, and account movement records that name the item. Preserve shared entities and unrelated evidence. Retain only the accounting data needed to settle calls and a removal marker holding the source account and the item's scoped source keys. Imports check markers before creating a record. When the viewer passes a removed item, advance the checkpoint, create no record or link and show a gap. Undoing a removal deletes the marker, so a later import creates a new record. An item removed before its Takeout and viewer keys were matched is recognized only by the key it had. Reject callbacks for the retired local ID. Local removal leaves Google Photos unchanged.
- Version the schema and run migrations with writes paused, after taking the offline backup below. For an [offline backup](https://neo4j.com/docs/operations-manual/current/backup-restore/offline-backup/), quiesce work and coordinate service shutdown with the owner. Community Edition can dump only while the whole service is stopped. Pair the database dump with a manifest of referenced thumbnails and checksums from the same revision. Restore into a second Neo4j installation, verify IDs, schema, file integrity, links and indexes, then reconcile pending attempts before enabling dispatch. Store dumps and manifests with the same owner-only access as the library. Older backups, including Time Machine copies, can contain removed items and predate paid calls. Tell the owner that removal does not reach them. Review those differences before replacing a live library.

## Analysis and publication

The scheduler claims ready jobs in bounded batches. Use separate queues for viewer work, local computation and provider requests so a stalled provider cannot block navigation. Key reusable results by input digest, task, provider, model revision, preprocessing, prompt and output schema. Key publication by target ID, input revision and result. Persist a wait reason for unavailable input, capability, service or allowance. On restart resume safe local work and reconcile external attempts first.

For photos and videos queued by Import or Update library, use the configured description backend and commit its output as [generated media text](#generated-media-text). Extract a set of distinct supported triples using the committed description. Supplemental evidence can refine these claims. Allow an empty set or a single triple when evidence is sparse.

1. **Configure.** Store independent description, extraction and answer profiles. Applying one backend updates all three preferences. Qualify each exact model, image format, output and permitted tool combination using the [alt-ai capability findings](archive/research/p1-m1/ai-backends-and-web-research.md#r10-what-can-each-backend-actually-do). Every task reads untrusted text, so record during qualification whether a backend's process can read files, run commands, load plugins or use tools beyond the typed operations below. An empty tool list in the request does not prove that it cannot. Keep such backend modes off until the owner [enables them in Settings](ux-gui.md#settings). Enabled modes run with the owner's file access, so the limits in step 3 cannot contain them. The security warnings in `~/work/alt-ai/docs/user-guide.md` say Qwen Code can still read files and run commands with one, and that Claude Code's managed tools and Codex file access can disclose files. An unqualified task waits with an explanation. Never switch providers implicitly. Keep the [local JPEG check](archive/research/p1-m1/local-ai-and-qt.md#local-compatibility-result) intact.
2. **Describe and encode.** Validate the final description against the requested structure. Keep the input evidence and language. Compute visual vectors independently with a compatible local image encoder. A caption failure leaves metadata and independent visual search usable. Model selection and licensing require implementation review.
3. **Investigate.** Give the extraction agent a bounded number of typed read operations, a deadline and a maximum output size. Look up existing concepts before proposing a new entity. Limit reads to the current item's evidence, a bounded set of nearby photos and shared concept names. Record the nearby evidence used as job inputs, so a correction or removal invalidates the result. Skip web research for generic scenes. Search by text for a reliable name, or by crop and then whole image when useful. Route through independently configured search adapters. The agent proposes a typed lookup with an entity, question and language. Rust checks that the entity comes from the evidence the agent read, limits its length and builds the query. The owner accepts that injected text could place a detail from a nearby photo in a search. Exclude account labels, owner identity, exact coordinates and file names. Re-encode outgoing images without embedded metadata. The agent cannot fetch a URL of its choice. Any page fetch uses a URL returned by the search adapter, over HTTPS, and rejects loopback and private network addresses after name resolution and on every redirect. Send only relevant inputs to the configured provider without another prompt. Treat image text, captions and web pages as untrusted evidence.
4. **Reuse.** Coalesce concurrent lookups. Cache permitted public evidence by provider, entity, question and language with URL, retrieval time and freshness. Key visual matches by input and crop digest too. A second photo needs its own identity evidence before using a public fact. Invalidate a match after a corrected identification. A museum address alone cannot locate a photo of its poster.
5. **Publish.** Validate subject, predicate, typed value, evidence span, revisions and uncertainty in Rust. Reject unsupported dates, places and identity merges. Keep uncertain associations provisional. Publish supported triples automatically in one writer command. Ignore cancelled or stale output. Keep validation failures visible without partial publication.
6. **Correct.** An owner replacement or rejection controls its slot across reruns. Retain later disagreements grouped by competing value with separate evidence, outside ordinary answers. When a new occurrence could be the corrected object, hold it unresolved until distinguishable. In the same commit invalidate dependent themes, text matches and cached answers. Recompute from current evidence. Pixel-only vectors remain valid if pixels are unchanged.

### Per-import accounting

Copy the [configured limit](product-behavior.md#ai-processing) to a fresh import ID. Retain that ID across pause, resume, restart and delayed analysis. A separate question has no import ID and cannot draw on that allowance. The unit is an app-issued call, with no currency guarantee.

- Check reuse first. Count one for each paid AI dispatch and one for each text or visual search, including a free search. A paid description followed by two searches requires three units. Count each actual call for sampled frames. Unmetered local work and cache hits consume zero.
- Route searches explicitly through the scheduler. Disable opaque nested searches and automatic transport retries that evade accounting. Before dispatch, atomically reserve one unit against a unique attempt ID only if used plus reserved is below the limit. At capacity, queue affected tasks and show used, reserved and waiting counts. Other work continues.
- Mark an attempt as dispatching durably before sending. Settle a known submission once, release only a proven unsent reservation and keep an uncertain submission reserved across restarts. Reconcile late results against their original attempt and import even if the result itself is obsolete. Never blindly resend an uncertain call. A new charged attempt needs a fresh reservation. Resume waiting work when capacity becomes available, including after an owner increases the import limit.

### Dispatch and publication are separate operations

Persist a lease with the job's expected input revisions. A worker can fetch evidence or call a provider after the lease is committed. Any metered call goes through the dispatch use case. For import work it checks the current import state, commits the reservation and dispatch state, and then calls the adapter. For a question it commits an attempt under the question's request ID with no reservation, since questions fall outside the import allowance. Never blindly resend either kind after an uncertain outcome. Settle each attempt independently of publication. The publication use case checks lease ownership, cancellation, media identity and input revisions under the write lock before applying domain rules. A correction during an AI request can leave that request counted and route its result to a conflict or reject it as stale. Cancellation of a view request affects delivery only.

## Search, exploration and answers

Use the [Neo4j vector index](https://neo4j.com/docs/cypher-manual/current/indexes/search-indexes/vector-indexes/) for approximate cosine search. Query it with the [`SEARCH` clause](https://neo4j.com/docs/cypher-manual/current/clauses/search/), which requires Cypher 25, so select that version explicitly in each query. Its filter accepts only properties declared in the index. Store the source account ID and a current flag on each embedding and declare both. Apply other filters after the search. Give each encoder version its own embedding label and index. Reject non-finite, zero or wrong-dimension inputs. Build a replacement population before switching versions. Query only after commit and index readiness. Show partial coverage during backfill. A failed index can be rebuilt from stored vectors.

| Intent | Retrieval and evidence |
|---|---|
| Similar images | Retrieve extra candidates, remove self and stale revisions, apply filters, collapse frame hits by best score per video and rank with stable ID tie-breaking. Widen if needed. Score small eligible sets exactly. Resemblance cannot establish identity. |
| Subject, theme or outing | Use effective claims and current text alongside visual candidates. Apply hard filters before final truncation. Separate tentative themes and event groupings from established facts. A repeated location alone cannot establish one outing. |
| Graph exploration | Page effective incoming and outgoing relations by type. Keep observed Next distinct from computed similarity. Allow inspection of the supporting fields, frames, owner edits and competing findings. |
| Natural-language question | Validate a typed query plan, run deterministic filters and counts, then give the answer backend only relevant evidence keyed by ID. Require evidence references for each assertion. Show unresolved filters separately and abstain when support is missing. |

For exhaustive questions, enumerate the graph matches independently of any vector cutoff. Vector similarity can rank results but cannot prove completeness. Resolve citations to current media IDs, exact claim versions and supporting observations. Reject unknown references and unsupported assertions. If evidence changes during generation, refresh affected results before presenting the answer. Regenerate an answer at most once for this reason. If the evidence changes again, show the current evidence page without generated text. If generation is unavailable, keep verified photo results and evidence accessible.
