# P1-M4 — Local Library Connection architecture

Status: Done

On 2026-12-13, `config/global_config.yaml` replaced Keychain, the private connection settings and the password field described here. [Current design](../../software-architecture.md#local-library)

Add a library-open path to the two-crate workspace from [P1-M3](milestone-03-scaffolding-architecture.md). Use the existing [runtime boundaries](../../software-architecture.md#runtime-boundaries) and make verified readiness a prerequisite for later storage operations.

## Runtime boundaries

| Boundary | Responsibility |
|---|---|
| Rust core | Define typed outcomes for inspecting, opening, and initializing a library. Apply identity, schema compatibility, and readiness rules to typed observations. Verify those rules with fake adapters and no Qt or Neo4j dependency. |
| Desktop adapters | Read macOS Keychain, verify the local peer and filesystem permissions, and run fixed, parameterized Cypher through the proposed single-instance Neo4j Query API. Translate transport failures and response errors into typed outcomes. |
| Desktop startup and Qt bridge | Own the connection lifecycle and pass a verified library handle to future use cases. Run connection and schema work on a worker. Publish only current results to QML through the queued delivery established in P1-M3. |
| Scaffold view | Show connection progress and the next action for a blocked state. Use a masked field for password entry and clear it after submission. Offer **Retry** after a connection failure. When setup is eligible, identify the target and offer **Initialize Library** and **Cancel**. Keep fixture search in the test path so setup failures cannot look like an empty photo library. |

## Connect and inspect

1. Read the nonsecret endpoint and database selection from private app settings. Require a loopback address and verify the actual connected peer. Disable proxies and redirects. On every new connection, verify that the process accepting that connection runs under the owner's account before sending credentials. A separate port check followed by an unchecked client connection leaves a race. Prove that the chosen transport preserves this check on the target Mac before wiring it to Keychain. Fail closed when peer ownership cannot be established. If the owner configures pinned HTTPS, enforce the configured certificate and reject a mismatch without falling back to HTTP. [Local library](../../software-architecture.md#local-library)
2. Confirm that the verified listener belongs to the configured Neo4j installation and that its data, log, and applicable TLS key paths have private access. Resolve links and account for ACLs and effective access through parent directories. Report inaccessible or unsafe paths as a setup problem. The owner corrects the service configuration. [Trust boundaries](../../software-architecture.md#trust-boundaries)
3. Verify the server requires authentication. Obtain a nondefault password from macOS Keychain or the owner's setup input and verify the credentials. Save newly accepted credentials in Keychain for that endpoint and username after the database passes the identity and setup eligibility checks. Use finite connection and request deadlines. Check both HTTP status and Query API response errors before interpreting results. Send only sanitized status to QML and static diagnostic codes to the rotating log. [macOS Keychain](https://developer.apple.com/documentation/security/keychain-services) · [Neo4j Query API](https://neo4j.com/docs/query-api/current/)
4. Inspect the supported server version and standard database, then read the library ID, schema version, constraints, and index definitions and states. On first use, distinguish a clean empty store, a compatible existing library, and an unrecognized or occupied store. Let the owner confirm opening a compatible library when no expected ID is recorded. Bind subsequent opens to the expected library ID stored in private app settings. A substituted or incompatible store requires owner action. Required constraints and their backing indexes must be usable before the library opens. Track vector readiness independently when a vector index is expected. [Neo4j index states](https://neo4j.com/docs/cypher-manual/current/indexes/performance-indexes/list-indexes/)
5. Invalidate readiness on connection loss or configuration change. Publish failures even if a background recheck cannot reach the worker. Recheck the endpoint and library on retry and discard previous view cursors. Reuse P1-M3 request IDs and receiver shutdown handling so an obsolete completion cannot enable work. Keep startup failures inline with a concrete recovery action and use a separate confirmation for initialization. [GUI acceptance checks](../../ux-gui.md#gui-acceptance-checks) · [Apple HIG alerts](https://developer.apple.com/design/human-interface-guidelines/alerts)

### macOS implementation

The supported layout uses an IPv4 loopback endpoint and the Homebrew Neo4j launcher. libproc checks the stable process identity, Java launch arguments, open data and log files, and the accepted socket whose addresses and ports match the app’s connected socket. libcurl gets that one socket through its open-socket callback. Each request uses a fresh handle, disables proxy and redirect forwarding, and supplies no alternate socket. HTTPS compares the configured leaf certificate before libcurl sends the request.

The filesystem checks reject writable ancestors outside the owner’s private directory, reject extended ACL entries that grant access, and reject links in protected data and log trees. The Neo4j data directory includes its transaction logs in the supported layout. The app keeps the endpoint, credentials account, and stable Neo4j database ID distinct from its own library ID. It writes the pending or bound state atomically under an owner-only settings directory. The setup worker reads a fresh snapshot on retry and periodically rechecks a ready connection. The synthetic search view is available through `--search-preview`.

## Initialize and resume

- Start with a versioned library record containing a stable ID, a fixed singleton key, and an initial revision. Install named uniqueness constraints for the singleton key and ID and verify their backing indexes. Add media, job, and vector schema in the milestones that first need them.
- Identify a clean database by the absence of graph data and foreign schema objects, accounting for Neo4j's default lookup indexes. After the owner confirms that target, persist a private initialization record with the endpoint, database, proposed library ID, and schema version before issuing the first write. Bind confirmation to the inspected target and recheck it before writing. Serialize initialization for that local target and use the dedicated instance without other writers during setup.
- Apply schema changes idempotently and verify their exact definitions. Commit the library record in a separate graph transaction, rechecking that the store still qualifies. Neo4j separates schema modifications from graph updates. [Cypher transaction rules](https://neo4j.com/docs/cypher-manual/current/introduction/cypher-neo4j/#cypher-neo4j-transactions)
- After interruption or an uncertain commit, inspect the database again. Resume only when it matches the recorded target and contains only the planned partial schema or the matching library record. Reuse the proposed ID. Unexpected data, identity, or schema blocks setup without cleanup. Persist the expected library ID and clear the initialization record only after the normal open checks succeed.

## Implementation and verification order

1. Define the open and initialization outcomes and test the readiness and retry rules using fake stores.
2. Qualify macOS peer verification, Keychain, and filesystem checks. Use a local fixture listener with synthetic credentials to confirm that rejected connections receive no authentication bytes.
3. Run adapter tests against a disposable Community Edition instance. Cover clean open, incompatible stores, schema and data interruption, ambiguous responses, and repeated initialization. Compare before and after state for every case that should preserve the database.
4. Wire startup and retry through the scaffold, then run the automated UI checks and Peekaboo on the target Mac. Record evidence against the [completion checklist](milestone-04-local-library-connection-overview.md#completion-checklist).
