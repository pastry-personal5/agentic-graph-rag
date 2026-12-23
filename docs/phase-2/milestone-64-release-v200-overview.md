# P2-M64 — Release v2.0.0

Status: Planned

Publish Phase 2 as v2.0.0. The Git tag and GitHub release use `v2.0.0`, and all nine Cargo workspace crates use `2.0.0`.

[Architecture](milestone-64-release-v200-architecture.md) · [Phase 2](phase-2.md#p2-m64--release-v200)

## Owner decisions

- On 2026-12-24, the owner set v2.0.0 as the Phase 2 release and decided that it waits for all unfinished Phase 2 milestones.

## Scope

- [P2-M28](milestone-28-version-200-acceptance-overview.md) owns acceptance. This milestone owns the upgrade check from v1.0.0, the version change, release notes, validation of the release commit, and publishing.
- Release source only, as in v1.0.0. The crates keep `publish = false`, and the signed `.app` bundle stays a [deferred owner decision](../product-behavior.md#deferred-owner-decisions).

## Completion checklist

- [ ] Every other Phase 2 milestone is `Done` or `Dropped`, and the other [exit criteria](phase-2.md#exit-criteria) hold.
- [ ] All release work is merged into `main`.
- [ ] A library created with v1.0.0 (schema 15) upgrades to the release schema with its records, corrections and evidence intact.
- [ ] `Cargo.toml` and the nine workspace entries in `Cargo.lock` use `2.0.0`, with no other dependency changes.
- [ ] The v2.0.0 release notes cover the changes since v1.0.0, backup and upgrade steps, and known exclusions.
- [ ] The [release validation](milestone-64-release-v200-architecture.md#validation) passes on the exact release commit.
- [ ] The owner approves publishing. The `v2.0.0` tag points to the validated commit, and GitHub shows the release as Latest.
- [ ] The evidence is recorded here, and Phase 2 is closed out and archived.
