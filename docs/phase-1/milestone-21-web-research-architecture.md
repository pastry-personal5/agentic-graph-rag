# P1-M21 — Web Research Architecture

Status: Planned

Add text and visual search ports, routed through the scheduler's dispatch use case, a public evidence cache, and typed lookup operations for the Analyze agent. Adapters are written after the [provider research](milestone-21-web-research-overview.md#open-owner-decisions) and the owner's choice.

## Ports and adapters

- Define a text search port (query, language, result limit) and a visual search port (prepared image bytes, optional crop, result limit) in the core, each returning typed results with URL, title, snippet and provider metadata. Keep transport in the desktop crate.
- Read provider credentials from the environment first and the private global configuration second, as Geoapify does. Keep keys out of logs and Settings storage.
- Disable opaque nested searches and automatic transport retries in each adapter so every call is accounted.

## Agent operations

- Extend the Analyze agent's typed read operations with `search_text(entity, question, language)` and `search_image(crop?)`. Rust checks the entity comes from evidence the agent read, limits its length and builds the query. The agent cannot supply a URL.
- Add `fetch_page(result_id)` for a URL the adapter returned. Require HTTPS, resolve the name and reject loopback and private addresses, and recheck on every redirect. Cap size and time. Treat pages as untrusted evidence.
- Re-encode outgoing images without embedded metadata. Never send account labels, owner identity, exact coordinates or file names.

## Accounting and reuse

- Route every search through dispatch with one reserved unit, a durable dispatching mark and single settlement. Questions never search. [Per-job accounting](../software-architecture.md#per-job-accounting)
- Coalesce concurrent identical lookups. Cache public evidence by provider, entity, question and language, and visual matches by input and crop digest, with URL, retrieval time and freshness. A cache hit costs zero.
- Store each used result as a `WebFinding` evidence node linked to the task and its inputs. A claim cites it like other evidence. Require identity evidence on the second photo before reusing a public fact, and invalidate a match after a corrected identification.
- Extend the [Status triple count](milestone-40-status-architecture.md#analyze-and-web-supported-triples) to count current effective Analyze tuples with verified WebFinding citations. Count a tuple once per owning item regardless of how many web results support it, and expose a numeric subset including zero after web provenance is supported.
- Extend removal cleanup to delete crop and image lookup results for the item and web findings no surviving claim cites. Add the records in the next schema version.

## Settings

Add **Web search** rows in **Settings → AI backends** for the text and visual providers, each with enable, test and status, and show search support in the Analyze setup estimate.

## Validation

Use fake adapters for all automated tests. Run the address and redirect checks against a local test server. Run one live qualification per chosen provider with synthetic public images and record it in the overview evidence.
