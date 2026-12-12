# Phase 1 — Photo graph foundations

Status: Active

Establish how the owner's Mac can turn Google Photos content into a graph, then design, scaffold and build the application described in [product behavior](../product-behavior.md).

## Exit criteria

- Research identifies the available photo evidence, its limits and the choices that affect the architecture.
- The software architecture describes how to get from photos to a managed graph.
- The application scaffold passes the [required checks](../contribution-guide.md#required-validation).
- The owner can use the [v1.0.0 capabilities](../product-behavior.md#intended-capabilities) on their Mac with a library at the target size.

## Milestones

### P1-M1 — Research

Status: Done

The [overview](milestone-01-research-overview.md) links the original research, the follow-up after the owner interview and the closeout evidence.

### P1-M2 — Software Architecture

Status: Done

The [overview](milestone-02-software-overview.md) and [evaluation](milestone-02-software-architecture.md) trace the [architecture](../software-architecture.md) from viewer to editable graph and cited answers.

### P1-M3 — Scaffolding

Status: Done

The desktop app searches synthetic records through the Qt bridge and an independently buildable Rust core. See the [completion evidence](milestone-03-scaffolding-overview.md#completion-checklist) and [architecture](milestone-03-scaffolding-architecture.md).

### P1-M4 — Local Library Connection

Status: Planned

Goal: Open, check and initialize the owner's Neo4j library securely.

### P1-M5 — Main Window Shell

Status: Planned

Goal: Provide the navigation, menus, dark appearance and bottom pane that later features use.

### P1-M6 — Takeout Import

Status: Planned

Goal: Import account-bound Takeout exports in batches that can resume after interruption.

### P1-M7 — Job Queue and Import Controls

Status: Planned

Goal: Run jobs one at a time from a queue. Start, stop, resume and cancel imports from the GUI and follow their progress, history and problems.

### P1-M8 — Browse by Capture Time

Status: Planned

Goal: Page through thumbnails and item details by capture date and time across accounts.

### P1-M9 — Google Photos Browser

Status: Planned

Goal: Sign in through the embedded viewer and verify the account and open item.

### P1-M10 — Update Library

Status: Planned

Goal: Apply incremental viewer changes and browse each account in Google Photos order.

### P1-M11 — Removal and Reimport

Status: Planned

Goal: Remove items with their private evidence and let the owner allow them to return.

### P1-M12 — Settings and AI Backends

Status: Planned

Goal: Configure a backend for each AI task, credentials, backend permissions and the call limit.

### P1-M13 — AI Tasks and Call Allowance

Status: Planned

Goal: Run recoverable AI tasks inside jobs within each job's call limit, using deterministic providers first.

### P1-M14 — Photo Descriptions

Status: Planned

Goal: Generate and store a title and description for each photo during import and update jobs.

Notes: See the [deferred Qwen compatibility decision](../product-behavior.md#deferred-owner-decisions).

### P1-M15 — Analyze

Status: Planned

Goal: Let the owner start analyze jobs that turn descriptions into validated, connected triples linked to their evidence.

### P1-M16 — Video Analysis

Status: Planned

Goal: Describe videos from opening frames and link findings to frame offsets.

Notes: See the [deferred video frame count](../product-behavior.md#deferred-owner-decisions).

### P1-M17 — Photo Search

Status: Planned

Goal: Find photos by text and filters, backed by the library.

### P1-M18 — Visual Similarity and Themes

Status: Planned

Goal: Find similar photos and shared themes with local embeddings and vector search.

### P1-M19 — Graph Exploration

Status: Planned

Goal: Explore media, entities, relationships and evidence interactively.

### P1-M20 — Owner Corrections

Status: Planned

Goal: Correct metadata and claims, with owner edits taking precedence over AI findings.

### P1-M21 — Web Research

Status: Planned

Goal: Enrich photos through text and visual web search, reusing results for recurring subjects.

Notes: See the [deferred search provider choices](../product-behavior.md#deferred-owner-decisions).

### P1-M22 — Ask

Status: Planned

Goal: Answer natural-language questions with citations to supporting photos.

### P1-M23 — Moves and Copies Between Accounts

Status: Planned

Goal: Review and confirm likely transfers while preserving each record's history.

### P1-M24 — Keyboard Shortcuts

Status: Planned

Goal: View, edit and reset shortcuts for every app action.

### P1-M25 — Scale and Recovery

Status: Planned

Goal: Measure performance with 100,000 synthetic items and verify backup and restore.

### P1-M26 — Review

Status: Planned

Goal: Let the owner review a set of photos and videos. An AI agent fixes their triples automatically, shows progress and lists changes that can be undone.

Notes: Builds on P1-M15, P1-M16, P1-M19 and P1-M20.

### P1-M64 — Version 1.0.0 Acceptance

Status: Planned

Goal: Verify the complete workflow, accessibility and security on the owner's Mac.
