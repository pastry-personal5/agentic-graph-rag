# P1-M4 — Local Library Connection

Status: Done

Open the owner's separately installed Neo4j library from the desktop app. Verify the service before sending credentials, initialize an empty database only with the owner's confirmation, and reopen the same library after restart.

## Scope

- Build on [P1-M3](milestone-03-scaffolding-overview.md). Add connection checks and a minimal setup and retry flow to the scaffold. Use macOS Keychain for the database password.
- Recognize a compatible library by its ID and schema version. Install the initial identity schema on first use and check required constraints and indexes on every open.
- Show actionable failures when the service is unavailable or unsafe, credentials are rejected, or the database is incompatible. Suspend imports, writes, and paid dispatch until the library passes its checks. Treat vector index availability as a separate capability.
- Run integration tests against a disposable Neo4j Community Edition instance with synthetic data. Document the owner-managed service setup and recovery steps.

The [main window shell](phase-1.md#p1-m5--main-window-shell), [Takeout ingestion](phase-1.md#p1-m6--takeout-ingestion), [photo search](phase-1.md#p1-m17--photo-search), and [vector retrieval](phase-1.md#p1-m18--visual-similarity) have their own milestones. This milestone checks schema compatibility. Schema upgrades and backup and restore follow the [recovery policy](../../software-architecture.md#writes-and-recovery).

## Implementation prerequisites

Finish P1-M3 first. Confirm the supported Homebrew service layout and listener verification on the target Mac using synthetic credentials. Obtain owner approval before adding a dependency or changing build tools. P1-M4 uses the existing [local library and trust requirements](../../software-architecture.md#local-library). The owner manages the installed service and confirms any first-use initialization on it.

## Completion checklist

- [x] Verify that a non-loopback endpoint, a wrong or unverifiable listener, and a listener replaced during reconnect receive no authentication bytes. Exercise the valid listener on the target Mac and verify that redirects and proxies cannot forward credentials. When pinned HTTPS is configured, verify that a certificate mismatch cannot fall back to HTTP.
- [x] Verify missing and rejected credentials, disabled authentication, and successful reopen from Keychain. Check that passwords and raw service responses stay out of preferences, UI status, and diagnostics.
- [x] Verify that unsafe or unverifiable access permissions on data, logs, or TLS private keys block the library and show a corrective action. Retry successfully after correcting the disposable service's permissions.
- [x] Detect an empty database with a read-only check. Verify that declining leaves it untouched and that confirming creates exactly one library with the expected schema. Reopen it after app and service restart and verify the same ID.
- [x] Interrupt initialization before and after schema changes and simulate a lost commit reply. Verify that retries converge on one ID, duplicate confirmations cannot create another library, and mismatched or foreign data is preserved. Verify that interrupted setup leaves the library unavailable until all checks pass.
- [x] Verify that an unexpected library ID, unsupported server or schema version, conflicting constraint, or failed required index blocks readiness. Verify that an unavailable vector index alone leaves the verified graph usable.
- [x] Exercise startup, retry, confirmation, and failure states through the running desktop app. Verify keyboard focus, accessible names and roles, and stale or closed-receiver delivery with automated tests and the [Peekaboo workflow](../../../AGENTS.md#ui-testing-and-visual-verification-with-peekaboo).
- [x] Pass [required validation](../../contribution-guide.md#required-validation), record results from the disposable service and target Mac, and update the user-facing setup and recovery instructions.

## Acceptance evidence

Validation used macOS 27.2.1 on Apple silicon and separate disposable Homebrew Neo4j Community 2026.11.0 instances with synthetic credentials. The opt-in integration test passed with ordinary setup and with persisted interruptions before schema creation, after the first constraint, and after the library transaction committed with a simulated lost reply.

- The integration test rejected nonmatching listeners before transmitting authentication bytes, blocked access when the fixture data path became readable through its ancestors, and retried successfully after restoring private access. The filesystem tests also reject multiply linked files in a protected tree.
- The HTTPS probes authenticated with the exact pinned certificate, rejected a different certificate before sending the request, and rejected an unpinned connection to the HTTPS endpoint. The correct pin worked with proxy environment variables set to an unused loopback port. A separate probe with Neo4j authentication disabled received a successful response without credentials, the condition the app blocks.
- Peekaboo verified the masked password field, rejected credentials, the explicit initialization dialog, cancellation with an empty store, and successful initialization. Reopening after both app and service restart used the saved Keychain item and showed the same library ID with one identity record and both required constraints.
- The integration test preserved occupied data and blocked a conflicting required constraint and a changed library ID. Core tests exercised incompatible schema and required-index state. A verified graph opened with vector readiness false.
- A same-port replacement received zero application bytes. A redirect probe stopped at HTTP 301, and a scan of fixture preferences and app diagnostics found neither the synthetic password nor raw service responses.
- The Qt bridge test covered stale and closed-receiver delivery. Qt Quick tests exercised focus, password clearing, retry, and the two confirmation outcomes. The managed shell required the offscreen Qt platform for the full automated suite. Live visual and accessibility checks ran through Peekaboo.
- `make check` passed with 12 desktop tests and four core tests. The opt-in disposable Neo4j integration test passed separately in all four modes. QML lint passed and Qt Quick Test reported 10 passing cases. [Setup and recovery](../../user-guide.md#open-your-library)
