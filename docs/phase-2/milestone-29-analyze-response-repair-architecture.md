# P2-M29 — Analyze Response Repair Architecture

Status: Done

Extend the existing Analyze evidence contract and bounded repair flow in the domain and library crates. [Overview](milestone-29-analyze-response-repair-overview.md)

## Implementation

- In `agr-domain` evidence validation, classify absent, malformed or inappropriate event subjects and missing or ambiguous matching events as claim-level repair problems. Keep only independently verified findings, including the existing dependency check for event-place links. Preserve envelope validation and the library's bounded retry and fallback behavior.
- Build mutually exclusive JSON schema alternatives from the controlled predicate and type pairs. Require `subject` on event-place claims and omit the field on other claims. The Rust validator continues to verify event links and literal evidence. Update the extraction and repair prompt and increment its version.
- Prefer an exact unique quote and derive its UTF-8 byte range locally, recovering from an incorrect numeric offset only if the quote occurs once in the cited source. Preserve valid offsets for repeated quotations and reject unresolved ambiguities. Keep literal value, word-boundary and evidence checks.
- Use synthetic source descriptions and replies reflecting the observed missing-subject and erroneous-offset patterns. Exercise the existing disposable Analyze repair flow and the live oMLX schema path. Record verification and any unavailable backend coverage in the overview.

## Review refinements

- Version the changed structured output schema independently of the extraction prompt, so claim provenance and evidence signatures both record the new contract.
- Treat negative, fractional and out-of-range numeric offsets as unusable offsets. Recover only when the quote has one exact occurrence. Repeated quotes still need a valid disambiguating integer offset.
- Validate the shape of an event subject before matching citations. Apply the ASCII word-boundary check to both event and place mentions in a `value_prefix` citation. Preserve localized terms without requiring whitespace.
- Report the original claim index and separate rejection rules for absent, ambiguous and rejected event dependencies. Keep distinct verified event occurrences and repair the ambiguous links that refer to them.
- Require the live Analyze qualification to publish findings successfully for both synthetic items.
