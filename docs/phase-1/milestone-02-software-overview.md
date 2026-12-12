# P1-M2 — Software Architecture

Status: Done

Design a local application that can turn the owner's [photo library](../product-behavior.md) into an editable graph and answer questions with verifiable photo evidence. Use the [P1-M1 findings](milestone-01-research-overview.md#follow-up-research-after-the-owner-interview) and the owner interview to resolve the storage and processing choices.

## Scope

Deliver the [software architecture](../software-architecture.md), [decision record](changelog.md#entries) and [implementation sequence](milestone-02-software-architecture.md#delivery-order). Review the design against synthetic cases. Leave application code, dependency changes, personal data access, live provider qualification and performance measurements to later milestones.

The owner chose the database deployment, integrated vector search, video analysis, configurable search providers and call accounting. The Rust module boundaries, Query API transport, thumbnail storage and recovery procedures are design recommendations. The implementation still needs to qualify the encoder, video sampling, providers and live viewer.

## Clean Architecture revision

- [x] Specify source dependency direction, module ownership and the composition root. [Runtime boundaries](../software-architecture.md#runtime-boundaries)
- [x] Define typed use-case interfaces and transaction boundaries for import, enrichment, correction and retrieval. [Use cases and ports](../software-architecture.md#use-cases-and-ports) · [Writes and recovery](../software-architecture.md#writes-and-recovery)
- [x] Trace requests through the revised boundaries and define how to verify them. [Design walkthroughs](milestone-02-software-architecture.md#design-walkthroughs) · [Boundary verification](milestone-02-software-architecture.md#boundary-verification)
- [x] Verify that the redesign preserves the owner decisions and that affected documentation links resolve. The link check passed across the documentation tree.

## Completion checklist

- [x] Record the [owner interview](changelog.md#entries) and distinguish decisions from recommendations in scope above.
- [x] [Compare graph stores and similarity methods](milestone-02-software-architecture.md#storage-comparison) at 100,000 photos, including correction, removal and restore.
- [x] Assign [Rust, Qt and adapter responsibilities](../software-architecture.md#runtime-boundaries) and trace commands, worker results and cancellation.
- [x] Trace [verified import, changed links, interrupted writes, resume and delayed image work](milestone-02-software-architecture.md#timeline-and-deferred-work).
- [x] Specify [automatic publication, corrections, web reuse and backend checks](../software-architecture.md#analysis-and-publication) and trace [usage recovery](milestone-02-software-architecture.md#call-limit-and-restart).
- [x] [Walk through a question before and after correction](milestone-02-software-architecture.md#correcting-an-answer-in-flight), verifying Q1 and Q7 replace Q1 and Q2.
- [x] Define the [scaffold boundary and later verification](milestone-02-software-architecture.md#delivery-order). Verified local links, headings and index coverage, with P1-M2 done and P1-M3 planned.

## Import and ordering revision

- [x] Specify the Takeout-first workflow, viewer change detection and source reconciliation. [Import and recovery](../software-architecture.md#import-and-recovery)
- [x] Define independent capture-time and Google Photos queries over the same records. [Independent library orders](../software-architecture.md#independent-library-orders)
- [x] Trace an initial export and incremental updates that change each order independently. [Takeout and incremental updates](milestone-02-software-architecture.md#takeout-and-incremental-updates)
- [x] Define Google account provenance, account-scoped imports and timeline isolation. [Source accounts](../software-architecture.md#source-accounts) · [Multiple Google accounts](milestone-02-software-architecture.md#multiple-google-accounts)

## Architecture review revision

- [x] Match the storage design to the installed Community Edition and the current Neo4j documentation. [Local library](../software-architecture.md#local-library) · [Writes and recovery](../software-architecture.md#writes-and-recovery)
- [x] Keep paging stable while an import commits. [Independent library orders](../software-architecture.md#independent-library-orders)
- [x] Trace a reordered timeline across runs and separate it from a cycle within one run. [Timeline and deferred work](milestone-02-software-architecture.md#timeline-and-deferred-work)
- [x] Let committed items finish analysis after Stop and define accounting for paid question calls. [Incremental changes](../software-architecture.md#incremental-changes-from-the-web-viewer) · [Dispatch](../software-architecture.md#dispatch-and-publication-are-separate-operations)

## HTML UX prototype

- [x] Open the [prototype](../prototypes/index.html) locally. Verified Search, Browse, Graph, Import, Update library and Settings in headless Chrome using the synthetic scenarios.
- [x] Verify pane sizing, keyboard navigation, focus restoration, and background progress across destinations. Chrome checks covered pointer and keyboard resizing, cited evidence, account switching, continued analysis after Stop, and removal and reimport.
- [x] Link the prototype and its [walkthrough](../prototypes/README.md) from the documentation index. Verified the documentation links and local assets.

The [validation exemption](../development-process.md#definition-of-done) applies. The walkthroughs are design reviews. No live viewer, Neo4j or AI integration ran.
