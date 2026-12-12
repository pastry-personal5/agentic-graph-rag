# P1-M6 — Takeout Ingestion

Status: Planned

Import photos and videos from an owner-selected Google Photos Takeout export into the verified local library. Keep stable account-scoped media IDs, sourced metadata and thumbnails, and resume an interrupted import from its last committed batch.

## Scope

- Bind one logical export to the Google account supplied by the owner. Accept ZIP, TGZ (`.tgz` or `.tar.gz`), multipart exports and extracted Takeout folders.
- Import usable photos and videos with available capture times, locations, captions and technical metadata. Keep sidecar and embedded observations with provenance. Store a thumbnail for supported photos and videos or record why thumbnail generation failed.
- Within an account, reuse the existing media ID only when exactly one item matches the bytes and the available source observations agree. Keep conflicting or ambiguous copies separate and record the issue. Keep independent records across accounts.
- Persist source bindings, batch receipts, checkpoints and item issues in Neo4j. Exercise the same ingestion entry point P1-M7 will call using a disposable-library harness.
- P1-M7 adds the file picker, queue, job controls and progress UI. P1-M8 adds capture-time browsing. P1-M9 and P1-M10 add the viewer, incremental updates and observed Google Photos order. Later milestones add AI descriptions, video frame sampling for analysis, vectors and full-library scale validation.

## Implementation prerequisites

Follow P1-M5 in the [milestone order](phase-1.md#milestones) and reuse the verified library connection from P1-M4. The owner approved adding Rust dependencies for ZIP, TAR, gzip and SHA-256 subject to license and version review, and using macOS Image I/O and AVFoundation for metadata and thumbnails. Qualify a small owner-selected private export before finalizing the sidecar mapping. Use synthetic fixtures in automated validation and keep the real export and any derived files on the owner's Mac outside the repository.

## Completion checklist

- [ ] Import equivalent synthetic media from ZIP, TGZ and an extracted folder. Split a sidecar and its media across numbered parts. Verify stable source keys and resume after moving the input or reordering the selected parts. Exercise a known missing part, changed input, changed bytes after inventory, wrong resume account and reliable exporting-account conflict. Verify that no affected batch commits.
- [ ] Import identical bytes from two accounts and verify separate IDs. Within one account, verify reuse across album entries and overlapping exports when there is one compatible digest match. Exercise conflicts, ambiguity, observations added by a previous reuse, and multiple candidates created within one batch. Compare source-to-media groupings across batch sizes, and verify stable IDs and provenance on replay.
- [ ] Verify qualified sidecar name variants, edited renditions, missing and malformed sidecars, duplicate paths, and ambiguous and unmatched candidates. Verify capture-time precedence, offset-free and unknown times, separate location and caption observations, and effective metadata after reuse. Verify bounded, correctly oriented photo and video thumbnails, one record per video, and its actual thumbnail frame offset.
- [ ] Exercise unsafe paths, links, unsafe folder replacement, oversized entries, expansion and staging limits, and malformed media. Verify that a skippable issue permits later valid entries to commit and a corrupt source that breaks enumeration preserves the durable cursor. Record peak inventory memory, staging usage and TAR scan counts for a representative synthetic multipart run and resume. Inspect retained files and logs for private data outside the planned observations, source bindings and thumbnails.
- [ ] Exercise fresh initialization and a bound P1-M4 upgrade in disposable Neo4j. Verify exact schema checks, stable library ID and settings, and protection against unexpected schema. Inject failures after partial schema, after schema version publication, after thumbnail publication before commit, and after the batch or final commit with a lost reply. Reopen and verify stable IDs, receipts, progress, issue counts and valid references. Exercise a stale concurrent commit and repair of a missing thumbnail both with and without a verified source.
- [ ] Verify terminal outcomes for a successful import with issues, an export with no usable items and an interrupted source. Verify that an account's first import becomes complete only after successful exhaustion with usable media, and that retrying finalization returns the same result.
- [ ] Import a small owner-selected private export on the target Mac into a disposable library. Verify layout, provenance, metadata and thumbnails and record sanitized outcomes. Use synthetic fixtures for formats and failure cases absent from the sample.
- [ ] Pass [required validation](../contribution-guide.md#required-validation) and record acceptance evidence here.

See the [architecture plan](milestone-06-takeout-ingestion-architecture.md) for sequencing and the handoff to later milestones.
