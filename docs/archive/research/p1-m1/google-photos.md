# Google Photos access and metadata

Status: Archived

P1-M1 research, 2026-12-12. Signing in, reading the owner's library and retaining a graph are three separate questions. The documented route for selecting existing photos leaves a location gap.

## R1. What sign-in provides

| Route | Coverage | Consequence for this project |
|---|---|---|
| Web viewer in `~/work/bu` | The owner signs in inside a Qt WebEngine profile and opens a photo. The app reads the viewer, Info panel and a display image. | Useful evidence about the owner's workflow. The page layout is unstable, and automated access carries a terms risk. |
| [Photos Picker](https://developers.google.com/photos/picker/guides/get-started-picker) | The signed-in owner chooses existing photos. A [session](https://developers.google.com/photos/picker/reference/rest/v1/sessions) allows up to 2,000 items. | Candidate for interactive selection. No unattended enumeration or ongoing access to the rest of the library. |
| [Library API](https://developers.google.com/photos/support/updates) | Since March 31, 2025, reads are scoped to app-created content. | Cannot read the owner's pre-existing collection using the old broad scopes. |
| [Ambient API](https://developers.google.com/photos/ambient/guides/about) | Curated playback on ambient devices. | A slideshow use case does not establish permission to index a library. |
| [Google Takeout](https://support.google.com/photos/answer/3024190?hl=en-GB) or owner-supplied originals | The owner exports files. Extra information may arrive in separate JSON files. | Candidate for a bulk snapshot with richer file metadata. It does not provide in-app sign-in or continuous synchronization. |

### What worked in bu

The checkout at `~/work/bu` (HEAD `aa0b642ca2bf`) documents an earlier successful owner sign-in and session persistence in `docs/archive/phases/phase-1/milestone-01-research-findings.md`, R1. That probe found map coordinates in five of five sampled panels and GPS in zero of four sampled viewer images. These small, separate samples explain why the panel mattered. They do not establish library-wide coverage. No sign-in or personal photo access was repeated here.

| Source under `~/work/bu` | Observed behavior |
|---|---|
| `qml/Main.qml`, `qml/BrowserLayer.qml`, `docs/user-guide.md` | A persistent browser profile opens the English Google Photos UI. The owner controls sign-in. |
| `qml/PageDriver.qml`, `qml/page-driver.js` | Requests target the Photos origin. The driver checks the current photo route, waits for a stable viewer and obtains display and preview JPEGs. The preview's long edge is capped at 1,024 pixels. |
| `crates/buddi-google-photos/src/{source,fetch,info}.rs` | Selection and fetch are serialized. The parser reads English date and time rows, an optional GMT offset, map coordinates and a possible place label. It can infer a missing year from the page date. |

**Limit on reuse.** Google's [terms](https://policies.google.com/terms?hl=en&gl=KR) restrict automated access that conflicts with machine-readable instructions. [Photos robots.txt](https://photos.google.com/robots.txt) disallows paths including `/photo/`, `/album/` and `/search/`. An interactive website login is different from an OAuth grant. Prior success in a slideshow does not establish permission or a supported contract for automated graph ingestion.

### A supported sign-in sequence to evaluate

1. Explain the intended graph, retention and processing to the owner. If the use case qualifies, request just the [Picker scope](https://developers.google.com/photos/overview/authorization) `photospicker.mediaitems.readonly`. Use the [desktop OAuth flow](https://developers.google.com/identity/protocols/oauth2/native-app) in the system browser with PKCE, a checked state value and a loopback redirect. [Google's OAuth policy](https://developers.google.com/identity/protocols/oauth2/policies) excludes developer-controlled embedded browsers for authorization.
2. Create a [picking session](https://developers.google.com/photos/picker/guides/sessions), open its picker URI in the owner's browser and follow the returned polling interval and timeout. Wait for `mediaItemsSet`. Cancellation, denial or expiry leaves the current graph intact.
3. [List every page](https://developers.google.com/photos/picker/reference/rest/v1/mediaItems/list) using the next token. The page limit is 100, so a full 2,000-item selection needs at least 20 list calls. Fetch permitted bytes with the bearer token before session expiry. [Base URLs](https://developers.google.com/photos/picker/guides/media-items) last up to 60 minutes and may expire earlier. Never store them as graph identifiers.
4. Delete the session after retrieval and clean up interrupted sessions. Separate import from slow AI work. If access lapses before a permitted copy is available, request a fresh selection. Missing items in a later selection do not indicate deletions.

### Can the graph persist?

The [Photos API policy](https://developers.google.com/photos/support/api-policy) lists approved use cases and limits how data and derived information may be processed. A general photo graph is not explicitly listed. The policy prohibits face clustering, restricts model training and transfers, and calls for disclosure, consent, deletion controls and encryption. Evaluate the actual owner-facing feature against those conditions before relying on Picker. Local inference alone does not settle eligibility.

[Google API Terms §5](https://developers.google.com/terms) restrict building databases and retaining API content unless the content owner expressly permits it or applicable law allows it. A selection alone does not resolve rights to every item, especially shared photos. Document authority, expiry, export and deletion for each class of retained evidence, including derived descriptions and vectors. Keep tokens outside the graph and out of logs.

**Recommendation for P1-M2.** Preserve the owner's Google sign-in goal. Evaluate Picker for explicit selections and owner-provided originals or exports for bulk history and GPS. If full automatic coverage is essential, record that gap explicitly. No supported route reviewed here provides it just by signing in.

## R2. What a photo can tell us

| Field | Evidence | Handling to evaluate |
|---|---|---|
| Identity | [Picker item ID](https://developers.google.com/photos/picker/reference/rest/v1/mediaItems) persists across sessions. A viewer route ID or export path is a different identifier. | Give each photo a local ID. Scope external IDs by owner and source. Track exact file bytes by digest and rendition type. Keep distinct source records even for identical bytes. |
| Capture time | Picker `createTime` is the media creation instant in UTC, distinct from upload time. [EXIF](https://exiv2.org/tags) can provide `DateTimeOriginal`, fractional seconds and `OffsetTimeOriginal`. | Keep the raw value, precision, source, local time, optional offset and derived instant separately. A file download timestamp is weak evidence. Do not assign the Mac's zone to a travel photo. |
| Location | Picker has no GPS field and the [download parameter](https://developers.google.com/photos/picker/guides/media-items) excludes location EXIF. Originals may have GPS. [Google Photos](https://support.google.com/photos/answer/11190100?hl=en-en) can estimate locations. | Validate latitude, longitude, hemispheres and range. Preserve camera GPS, owner edits, map display and visual guesses as different evidence. A displayed pin is not proof of camera GPS. Missing coordinates stay unknown. |
| Description | The Picker schema exposes file and camera fields but no owner description. An export may supply additional text. `bu` generates its own caption and detail. | Keep owner text, imported metadata, visible text and model prose separate. Preserve the original language and never overwrite an owner edit with a regenerated caption. |
| Technical detail | Picker may supply file name, MIME type, dimensions, camera and exposure details. [Image I/O](https://developer.apple.com/documentation/imageio/exif-dictionary-keys) exposes file metadata on macOS. | Extract from the highest-quality permitted source before resizing. Retain only fields with a defined use. |

**Synthetic case.** Photo P17 has a Picker time of 2025-05-03 23:15 UTC. A matched original reads 2025-05-04 08:15 at +09:00. These describe one instant, with May 4 as the original local date. Without the offset, retain both observations and leave their equivalence unresolved. Without GPS, a caption mentioning a harbor cannot place P17 in Busan.

If the original instead reads 09:15 at +09:00, the two instants disagree by an hour. Keep both records and surface the discrepancy. An owner correction can select the date used for search while preserving the source values. An explicit offset establishes an instant but cannot identify a unique time zone or city.

For exports, match sidecars within their directory using available names, timestamps and content evidence. Flag ambiguous matches, edited variants and repeated album entries. Inspect a small owner-chosen export before defining a field mapping. Google documents secondary JSON but the cited guide does not guarantee a specific sidecar schema or naming convention.
