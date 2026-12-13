# P1-M6 — Takeout Ingestion Architecture

Status: Done

Read one Google Photos export as a bounded, account-scoped source and commit it to the verified local Neo4j library. Give P1-M7 a queue-independent entry point and a durable session it can start or resume.

## Boundaries

| Area | Responsibility |
| --- | --- |
| `crates/agentic-graph-rag-core` | Define import inputs, source keys, checkpoints, receipts and typed issues. Own account binding, sidecar association, metadata and identity rules. Exercise them with fake adapters and without Qt or Neo4j. |
| Takeout adapter | Inventory ZIP, gzip-compressed TAR and extracted folders. Verify source identity and stream bounded media and JSON. Keep archive readers, filesystem handles and paths inside the adapter. |
| macOS media adapter | Use Image I/O and AVFoundation for embedded observations and thumbnails on a worker. Own native objects, decoding limits and private staging files. |
| `src/local_library` and asset storage | Extend P1-M4's verified transport for explicit transactions. Own schema inspection and migration, import writes, thumbnail publication and recovery. |
| Integration harness | Open a verified disposable library, run the same entry point P1-M7 will call, inject interruptions at defined boundaries, and inspect durable state after reopen. |

## Verify and enumerate the source

1. Accept one extracted root or the explicitly selected ZIP or TGZ parts of one export, plus the owner-entered Google account. Check qualified manifest and part-number evidence for mixed sets, repeated selections and known gaps before any media commit. Proceed with an issue when the evidence leaves completeness unknown. Accept the folder and part layouts qualified by the sample and synthetic fixtures. Preserve the supplied address for display and use one versioned lookup rule that trims surrounding whitespace and folds ASCII letter case while preserving dots and plus tags. Only explicit exporting-account evidence can conflict with the supplied account. Shared-media attribution records provenance for the item.
2. Calculate a versioned fingerprint from a canonical, length-delimited encoding of the source kind and sorted raw archive-part digests with multiplicity, or sorted exact relative paths and file digests in the extracted Google Photos subtree and qualified manifest. Keep display paths outside identity. Recompute the fingerprint on each attempt. Resume only with the same account, fingerprint and inventory version. A moved export or reordered selection can resume. A changed set requires a new session and preserves the original checkpoint.
3. Build a bounded inventory before committing media. For seekable ZIPs, hash the raw parts sequentially and verify the blocks read by the ZIP reader against that pass. Charge the block digest table to the inventory budget. For TGZ, hash the raw stream consumed by inventory through end of each part and verify entry digests on the ingestion pass. Record verified size and digest for each eligible media entry and sidecar. Use part digest, deterministic occurrence among byte-identical parts, and entry ordinal for archive locators. Use validated exact relative paths for folder locators. Derive the work order from those locators, including standalone issues, and version it with the parser and matching rules. Preserve the original order across batch sizes and resume. Reject an unsupported inventory version before writing to the session.
4. Verify the media bytes against the inventory before sending those same bytes to native decoders. Parsed sidecar observations are from the verified inventory. For an extracted folder, enumerate and open relative to the selected directory handle with no link following, then verify the opened object's type and content. For TGZ, keep a sequential reader across batches and replay the prefix of each required part at most once per attempt. Verify raw and container integrity through the end of each part and recheck the selected source against the inventory before finalization. Combine this with the ingestion pass where possible. A source change detected during media processing blocks that batch. A change detected during the final check blocks finalization and preserves prior receipts for batches prepared from verified bytes.
5. Process the Google Photos subtree and qualified manifest. Reject traversal, absolute paths, links, special files and unsafe path encodings. Use generated staging names. Treat duplicate logical file paths as distinct archive entries and exclude ambiguous paths from sidecar matching. Repeated directory markers across parts are allowed. During qualification, record numerical limits for input parts, compressed and expanded bytes, entry count, paths and nesting, media and sidecar sizes, parser and decoder work, inventory memory, aggregate staging, and batch entries, bytes and writes. Count skipped data toward limits when read or expanded. A limit on one entry yields a skippable issue when the reader can reach the next entry within the remaining budgets. Exhaustion of a source-wide budget or loss of reliable framing interrupts the session at the last durable cursor.

## Match media and normalize observations

- Match sidecars within the same logical parent directory, across all selected parts. Parse verified sidecars during inventory and keep the typed observations within its budget. Use a ranked table of qualified filename patterns and corroborating fields. Attach a pair only when each is the other's unique highest-ranked candidate in the full inventory. Resolve ties as issues without falling back to a weaker candidate. Keep edited renditions distinct. Report ambiguous, malformed and unmatched sidecars with stable source locators. Continue with usable media when its sidecar is unavailable. Google's export guide documents secondary JSON files, so verify naming and field rules with the sample and synthetic fixtures. [Google Photos export guide](https://support.google.com/photos/answer/3024190?hl=en)
- Preserve each source's filename, detected media type and available technical metadata, caption, capture time and location with entry and field provenance. Validate timestamps and coordinates and retain embedded and sidecar observations separately. Use a valid associated Takeout capture instant ahead of valid offset-bearing embedded capture time. Preserve offset-free time with its original precision and keep it out of the comparable capture index. Upload, modification and archive timestamps have no capture-time precedence. Qualify missing-value sentinels by source field and preserve valid zero coordinates where the field defines them as values.
- Under the library write lock, look up the source key `(account ID, export fingerprint, entry locator)` first. An existing mapping must agree with the verified rendition digest and reuses its ID. Otherwise look up at most two candidates for the account and exact rendition digest, including records added earlier in the batch. Reuse a media ID only when the digest finds exactly one candidate and imported observations are compatible. For each comparable field both sides supply, compare the normalized sets from all retained import observations, including across embedded and sidecar sources. Compare instants in UTC, offset-free times separately at their original precision, coordinates numerically, and captions after normalizing line endings. Missing values carry no conflicting evidence. Keep a bounded summary of those normalized sets with the media record for compatibility checks. Keep filenames and album paths as provenance. Persist a separate record plus a typed issue when observations conflict or the digest has multiple candidates. Keep provenance on every source mapping and update effective metadata using the documented field precedence and stable source-key order for equal-priority observations. All viewer positions start unverified. Require the same grouping across batch sizes from the same starting state without intervening writes.
- Check the detected format, dimensions and applicable video limits before decode. Generate an orientation-correct still thumbnail for a photo and an opening-frame thumbnail for a video. Record the actual presentation offset of the chosen video frame and the thumbnail recipe version. Each video produces one media record. Count a verified media rendition recognized by the media adapter as usable when its thumbnail alone fails. Unsupported, unreadable or over-limit renditions receive an issue and count as skipped. Use private, quota-limited staging for seekable inputs and identify active staging so cleanup only reclaims abandoned files. Retain a scoped source locator and rendition digest so later features can verify reacquired media.

## Extracted sample qualification

The owner-selected export uses `Takeout/Google 포토/`, the Korean Google Photos service directory. Add it alongside `Takeout/Google Photos/` as an explicit source root. Treat localized year folders and ordinary album folders alike for enumeration. Their names contribute to the source locator and carry no capture-time or account evidence.

Inventory version 3 compares canonically equivalent Unicode filenames and JSON titles when pairing sidecars within a directory. Preserve the original paths in fingerprints and source locators. Tied normalized matches remain ambiguous. Resume version 2 sessions with their original filename comparisons and work positions.

A read-only inventory found 2,610 media files and 2,607 sidecars across four leaf directories. Every sidecar used `<complete media filename>.supplemental-metadata.json`, matched exactly one sibling by that name, and had a JSON `title` equal to the sibling filename. Qualify that exact, title-corroborated match at the highest rank. A synthetic extracted fixture should cover the Korean service directory, a year folder, a generic album folder and a media entry without a sidecar. Use synthetic fixtures for legacy suffixes, truncated names and edited renditions, and qualify those rules separately before enabling them.

| Observed field | Planned handling |
| --- | --- |
| `title` | Use the complete filename for corroboration within the same directory. |
| `photoTakenTime.timestamp` | Parse the decimal Unix seconds as the Takeout capture instant. Use the numeric field independently of the display text locale. |
| `creationTime` | Preserve separately when needed for provenance. Use capture-time evidence for chronological placement. |
| `description` | Keep nonempty text as a sourced caption. |
| `geoData` and `geoDataExif` | Keep separate Takeout and camera location observations when valid. The sample has 184 `geoData` objects with latitude, longitude, altitude and both span fields all zero, each with `geoDataExif` absent. Cover that full pattern as a missing-location case in fixtures. Preserve zero latitude or longitude in otherwise valid observations. |

Observed media extensions were HEIC, JPEG, PNG, WebP, GIF, MOV and MP4. The sample accounts for about 6.87 GB of media, with a largest file of about 45 MB. Use these measurements when qualifying resource limits. File extensions and directory inventory establish the fixture coverage. Native decoder coverage, thumbnail output, and a disposable-library import still require acceptance runs.

## Open and upgrade the library

- Extend the exact schema allowlist and readiness checks in `src/local_library/neo4j.rs` and `crates/agentic-graph-rag-core/src/library.rs` by graph version. The P1-M4 inspector expects the base schema and a library singleton without ingested data. Recognize it as an upgrade candidate and recognize the new schema with import records present. Keep the P1-M4 `library-state.json` format readable by giving it a version independent of the graph schema version. Preserve endpoint, database ID, library ID and Keychain lookup.
- Before upgrading a bound library, pause writes and coordinate the offline backup in the [write and recovery rules](../software-architecture.md#writes-and-recovery). Gate writes while upgrade is pending. Persist upgrade intent after the backup and before the first schema change, in owner-only state shared by settings directories for the verified database ID and library ID. Include source and target versions. Reuse the lock in the verified Neo4j data directory that P1-M4 can acquire before the library ID exists. Use it for initialization, migration and asset writes. After obtaining the lock, recheck identity and schema before mutating. Resume only an exact allowed subset of the planned definitions with matching intent and expected pre-upgrade data. Preserve the database on unexpected definitions, data or identity.
- Add versioned definitions for account IDs and lookup keys, sessions, media, scoped source mappings, immutable observations, issues and receipts. Give each durable identity a named uniqueness constraint. Store thumbnail references with rendition identity, recipe version and checksum. Add an account-and-digest lookup and capture-time indexes for both all-account and account-scoped paging, using media ID as tie breaker. Keep the digest lookup nonunique. Verify definitions and readiness before publishing the new schema version in a separate graph transaction. On an uncertain reply, inspect the graph version and schema under the library lock before clearing intent. Fresh initialization keeps P1-M4's confirmation and recovery rules and verifies the same final schema.

## Import session contract

| Operation | Result and guarantees |
| --- | --- |
| Start | Takes the verified library, owner-supplied account, selected source and caller request ID. After source verification, creates a session bound to that library, account, fingerprint and inventory version. Repeating the same start request returns the same session and a changed binding for that request ID fails. A deliberate new start can use the same export and encounter existing source mappings. |
| Resume | Takes a session ID and expected account in the verified library. Check identity and return a persisted terminal result if present. For an unfinished session, verify the reselected source before returning an attempt at the last committed cursor. An unavailable or changed source leaves the cursor intact. |
| Run one batch | Takes a verified attempt, expected cursor and stable batch key. Returns a durable receipt with the next cursor and counts, or a typed interruption. The caller controls whether to request another batch. |
| Finalize | Takes the expected end cursor, a verified source exhaustion result and a stable finalization key. Returns the same terminal receipt on exact replay. Resolving an already committed receipt requires the verified library and request identity alone. |

Scope receipts to the session and bind each key to the operation, cursor range and canonical verified work identity. Treat progress counts as counts of media entries. Each accepted media entry contributes once to new or reused, each rejected media entry contributes once to skipped, and issue totals are independent. A terminal result can report success with issues or no usable media. Missing, changed and unreadable sources return typed interruptions or failures with the durable cursor. P1-M7 maps those outcomes to job states and decides whether another attempt is allowed. Expose issues through bounded reads keyed by session and work position, with private entry references kept out of logs.

## Commit and recover

1. Extend the verified transport with explicit Query API begin, execute, commit and rollback operations. Keep the P1-M4 peer and TLS checks on each connection. Validate each response according to its operation and inspect API errors even on HTTP acceptance. Commit acknowledgments can omit query rows, so handle them independently of the existing row parser. Treat transaction IDs as opaque path segments and check library identity before writes. Keep deadlines finite and test the protocol against the disposable instance. [Neo4j Query API transactions](https://neo4j.com/docs/query-api/current/transactions/) · [Query API endpoints](https://neo4j.com/docs/query-api/current/endpoints/)
2. Verify inputs and prepare a bounded batch outside the graph transaction. Resolve one private asset root from the verified library identity, shared across settings directories. Hold the library filesystem lock from thumbnail publication through commit or receipt resolution and use it for recovery and cleanup. Publish immutable, owner-only files with generated names and library-relative references. Flush file contents and persist the directory entry before committing a reference. Use stable asset identity on retry and verify any existing file before reuse.
3. Open the graph transaction and acquire the library singleton write lock before reading the session, receipt or digest candidates. Check the binding and stored receipt before the expected cursor. An exact replay returns the stored result, while a mismatched request or stale cursor fails without changing data. Within that transaction, apply media and provenance in work order, store issues and thumbnail references, advance the cursor and write the receipt. Advance the library revision when visible library data changes. Send commit only after the transaction has taken the graph lock and successfully written the receipt. [Neo4j write locking](https://neo4j.com/docs/operations-manual/current/database-internals/concurrent-data-access/)
4. When the commit reply is lost, resolve it in a new transaction behind the same graph lock before retry or asset cleanup. A receipt found after acquiring the lock proves the batch committed. An absent receipt after that lock is acquired allows retry. If identity or lock acquisition cannot be verified, preserve published files and report an unresolved outcome. On reopen, use the order filesystem lock then graph lock before classifying orphans, so a server-side commit in progress is resolved before cleanup. Reconcile only app-owned assets against committed references. Repair missing or damaged thumbnails from a verified rendition without changing its media ID. Record a durable repair issue when the source is unavailable and resolve it after repair.
5. Commit entry-level issues with the associated work position. A missing or changed source can resume only when the original binding is restored. An integrity failure that prevents trustworthy enumeration ends the attempt at the last durable cursor. Record successful exhaustion separately from an interrupted, damaged or empty import. Mark the account's initial import complete only after successful exhaustion with at least one usable entry, including a reused entry. An empty or all-rejected source still records its terminal result and issues and leaves account readiness as it was. Keep account addresses, paths, filenames, captions, locations and raw errors in private storage only as needed for provenance and recovery. Logs use sanitized issue codes and counts.

## Implementation record

### Dependencies

| Crate | Version | License | Use |
| --- | --- | --- | --- |
| `zip` | 9.9.0, pinned exactly | MIT | Central directory and Deflate entries. Its `unstable` entry iterator keeps duplicate paths that `ZipArchive` silently merges. Review that API before changing the version. |
| `tar` | 0.4.46 | MIT or Apache-2.0 | Header and PAX record parsing. The app's own bounded stream reader replaces `tar::Archive`, which reads long-name records without a size limit. |
| `flate2` | 1.1.11 | MIT or Apache-2.0 | gzip with the Rust `miniz_oxide` backend. |
| `sha2` | 0.11.3 | MIT or Apache-2.0 | Part, entry, thumbnail and identity digests. |

Every crate these add to the macOS build is available under MIT, Apache-2.0, Zlib, 0BSD, CC0-1.0, MIT-0 or the Unlicense. `unicode-ident`, a build-time dependency already in use, also requires Unicode-3.0.

### Limits

| Resource | Limit |
| --- | --- |
| Selected parts | 128 |
| Entries in one export | 1,000,000 |
| Compressed and expanded bytes | 4 TiB each |
| Entry path | 1,024 bytes and 16 levels |
| Media entry | 4 GiB |
| Sidecar | 256 KiB |
| Inventory memory | 512 MiB, including the 1 MiB block digest tables |
| Image | 250 million pixels and 10,000 frames |
| Video | 250 million pixels per frame, 24 hours and 30 seconds for each AVFoundation request |
| Batch | 50 entries and 512 MiB. One larger entry forms its own batch. |
| Staging | One media entry at a time |
| Thumbnail | 512 pixels on the longer side, stored as JPEG without source metadata |

### Sidecar matching

Each rule requires the same logical directory and the stated JSON `title`. A higher rank wins. Equal ranks are recorded as ambiguous.

| Rank | Sidecar for `photo.jpg` | Required title |
| --- | --- | --- |
| 5 | `photo.jpg.supplemental-metadata.json` | `photo.jpg` |
| 4 | `photo.jpg.json` | `photo.jpg` |
| 3 | The first rule's name cut to 46 characters before `.json` | The complete filename |
| 2 | `photo.jpg(1).json` or `photo.jpg.supplemental-metadata(1).json` for `photo(1).jpg` | `photo.jpg` |
| 1 | The sidecar of `photo.jpg` for `photo-edited.jpg` or `photo-수정됨.jpg` | `photo.jpg` |

An edited rendition gets a sidecar only when the original is absent, since one sidecar attaches to one media entry. The sample qualifies rank 5. Synthetic fixtures cover the others.

### Decoder coverage

| Format | Private export | Synthetic fixture |
| --- | --- | --- |
| HEIC | 1,943 | Yes |
| JPEG | 385 | Yes |
| QuickTime movie | 46 | Yes |
| PNG | 12 | No |
| GIF | 2 | No |
| MP4 | 2 | Yes |
| WebP | 0. All five are in skipped folders. | One-pixel image |

Every imported item in the private export has a thumbnail.

### Decisions made during implementation

- **Trash and Locked Folder.** The owner chose to leave both out. The import recognizes their English and Korean folder names and the `trashed` and `inLockedFolder` sidecar fields. It records one issue for each skipped folder and one for each flagged item outside those folders. [Owner decision](../product-behavior.md#import-and-timeline-order)
- **Comparing instants.** Compare capture instants at whole seconds because Takeout stores no fraction. Compare coordinates within 0.00001 degrees. Stored observations keep their original precision.
- **Folder safety.** Open folder entries with macOS `O_NOFOLLOW_ANY` below the resolved base directory, which rejects a link in any component, then verify the opened file's digest. This replaces a retained directory handle.
- **Completeness.** No qualified export lists its parts or files, so every import records `completeness_unknown`. A gap in recognized part numbers stops the import. A missing last part cannot be detected.
- **Exporting account.** Only an `archive_browser.html` that states an account can conflict with the owner's entry. The private sample has no such file, so synthetic fixtures qualify this rule.
- **Upgrade.** The app opens a P1-M4 library as before, and imports stay blocked until its upgrade finishes. The upgrade accepts a private Neo4j dump file and records its size and digest. Only the owner can confirm that the dump came from this library. P1-M7 adds the confirmation screen.
- **Truncated images.** Image I/O reports a truncated image as complete, so its thumbnail can be partly gray without an issue. Digest checks still reject damage that occurs after the inventory.

## Delivery order

1. Review versions and Apache-2.0 compatibility for the approved ZIP, TAR, gzip and SHA-256 dependencies. Qualify the owner's private sample layout and record supported matching patterns and field mappings. Build synthetic fixtures for those patterns and their ambiguous cases. Qualify representative photo and video formats such as JPEG, HEIC, MP4 and MOV and record the decoder coverage. Record the source and batch limits and probe the verified transport and lock behavior against disposable Neo4j before building the write path.
2. Implement source inventory, typed import rules and media processing. Measure inventory memory, peak staging and TAR scan counts on a representative synthetic multipart run and after an interruption. P1-M27 covers full-library performance and recovery.
3. Implement schema inspection and upgrade, commit and recovery. Use the disposable P1-M4 fixture setup and add failure injection around source reads, migration, publication and commit. Exercise the same import session after reopen.
4. Verify the queue-independent contract from start through reopen and resume. P1-M7 adds queue ordering, job generation checks and controls. P1-M8 consumes capture metadata and thumbnails. P1-M11 adds removal-marker checks to source-key resolution. P1-M14 and P1-M16 add description tasks and consume verified rendition or frame references.

See the [completion checklist](milestone-06-takeout-ingestion-overview.md#completion-checklist) and [import contract](../software-architecture.md#first-import-from-google-takeout).
