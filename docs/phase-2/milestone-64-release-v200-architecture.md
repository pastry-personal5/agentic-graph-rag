# P2-M64 — Release v2.0.0 Architecture

Status: Planned

Prepare one release commit on `main`, validate it locally, and publish that exact commit. The repository has no CI. [Completion checklist](milestone-64-release-v200-overview.md#completion-checklist)

## Upgrade from v1.0.0

v1.0.0 shipped library schema 15, and later Phase 2 milestones can raise the current version more than once. Check which versions the `db-upgrade` suite seeds. If it doesn't cover schema 15 to the release schema, extend it. A failed upgrade blocks the release.

## Version and release notes

1. Set `version = "2.0.0"` under `[workspace.package]` in `Cargo.toml`. Every crate inherits it. Refresh only the workspace entries in `Cargo.lock`.
2. Leave the `"1.0.0"` in `crates/ai/src/backends.rs`. It is a fake Codex version in a test.
3. Write `docs/releases/v2.0.0.md` and link it from the documentation index. Use absolute links so that they work in the GitHub release.

## Validation

Run these on the release commit under the [required validation](../contribution-guide.md#required-validation) rules:

1. `make check` and `make test-full`.
2. The scripted native GUI suites, and the applicable live provider suites on oMLX. Live Ollama tests stay exempt.
3. `make rel-build`, then a launch of the release build.
4. `cargo metadata` reports `2.0.0` for all nine workspace crates.

If a fix changes the commit, validate the new commit.

## Publishing

The repository is public, so get the owner's explicit approval first.

1. Push `main`, tag the validated commit `v2.0.0`, and push the tag.
2. Run `gh release create v2.0.0 --verify-tag` with the release notes, without their title and status lines.
3. Check that the remote tag matches the validated commit and that GitHub shows v2.0.0 as Latest.
4. Record the evidence and close Phase 2 in a follow-up documentation commit.

Never move a published tag. Fix a problem found after publishing in a patch release.
