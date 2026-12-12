# P1-M9 — Google Photos Browser

Status: Planned

Open Google Photos from the main window, let the owner sign in and switch accounts, and verify the account and currently open item for Update library.

## Scope

- Embed the Google Photos website with a dedicated private browser profile. Keep the browser session and open item when returning to the app and restore destination selection, scroll and focus.
- Qualify account and open-item verification for the main Google Photos timeline. Present signed-out, ambiguous and unsupported states clearly.
- Provide browser and identity observations to [P1-M10](milestone-10-update-library-overview.md). P1-M10 owns Next traversal, media acquisition and library writes.

## Implementation prerequisites

Use the [architecture plan](milestone-09-google-photos-browser-architecture.md) and [viewer trust boundary](../software-architecture.md#trust-boundaries). Qt WebEngine is the proposed new dependency. Get owner approval for its version, licensing and any build changes before adding it. Qualify site behavior independently of the [earlier bu prototype](../archive/research/p1-m1/google-photos.md#what-worked-in-bu).

## Completion checklist

- [ ] With the owner controlling credentials on the target Mac, verify sign-in, sign-out, switching between accounts and retained session on reopening the app when the site permits it.
- [ ] Verify that a main-timeline photo and video produce stable account and item observations. An ambiguous account, album or shared context, expired session, unsupported page or stale reply leaves the viewer in the appropriate unverified state.
- [ ] On controlled fixtures, reject disallowed origins, certificate errors, popups, downloads, device permission requests, malformed replies and replies from a prior navigation or account state. Verify that credentials and signed URLs stay out of the bridge and logs.
- [ ] Open and close the browser by pointer and keyboard from Browse and Import. Verify the visible Close Google Photos action, focus recovery, and retained app and browser state.
- [ ] Verify development and packaged macOS startup and run the [required Cargo, Qt Quick and Peekaboo checks](../contribution-guide.md#required-validation). Record synthetic and live evidence independently.
