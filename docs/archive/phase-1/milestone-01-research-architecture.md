# P1-M1 — Research approach

Status: Done

Trace one synthetic photo across the boundaries below to answer the [research questions](milestone-01-research-overview.md). These boundaries organize the investigation and leave the software architecture to P1-M2.

| Order | Boundary | Evidence to collect |
|---|---|---|
| 1 | Owner → photo source | Compare the visible browser session in `~/work/bu`, Google APIs and an owner export. Record coverage and policy constraints before assuming access. |
| 2 | Source → evidence | Separate pixels, source identifiers, metadata and human text. Test the reasoning against a missing offset, an absent location and a repeat selection. |
| 3 | Evidence → AI | Check `~/work/alt-ai` capabilities, distinguish captions from image vectors and follow an unsupported inference through rejection. |
| 4 | AI → graph | Compare storage models using the same triples, provenance, retrieval question and edit history. |
| 5 | Worker → Qt | Compare `bu` and the [provided CXX-Qt study](https://github.com/pastry-personal5/ai-anki-deck-creator/blob/main/docs/research/cxx-qt.md) for progress, cancellation and safe result delivery. |

Use published documentation for service contracts, source inspection for prior behavior and read-only checks for the Mac. Record any untested conditions alongside the corresponding finding.

## Follow-up method

Use the [interview decisions](../../product-behavior.md) as constraints. Compare the prior projects' actual viewer and provider behavior with the proposed workload. Exercise ordering, interruption, usage limits and corrections on synthetic records. Distinguish arithmetic estimates and simulated outcomes from measured application performance. Leave database selection to P1-M2 and Qwen qualification to implementation.
