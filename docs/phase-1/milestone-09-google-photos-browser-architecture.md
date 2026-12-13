# P1-M9 — Google Photos Browser Architecture

Status: Planned

Keep the embedded viewer and its credentials in the desktop layer. Expose bounded, typed observations to the core through a viewer port that can be exercised with a fixture.

## Browser and profile

- Qualify Qt WebEngine with the installed arm64 Qt toolchain before committing to the dependency. Check version and licensing, startup ordering, development and bundled launches, helper signing and deployment of resources and QML imports. Use a library-independent, owner-only profile and cache, with separate fixture storage. Keep settings and library data free of browser cookies, session tokens and signed fetch URLs. [Qt WebEngine profiles](https://doc.qt.io/qt-6/qml-qtwebengine-webengineprofile.html) · [Qt WebEngine deployment](https://doc.qt.io/qt-6/qtwebengine-deploying.html)
- Keep the browser alive when hidden. It occupies the content and list pane space while open. Keep the toolbar, navigation and bottom pane available and give the browser a visible close action. Restore the previous destination and focus when closing. Keep focus out of the hidden view and make the current site origin and load failures visible in the app chrome. [Main window layout](../ux-information-architecture.md#main-window-layout)
- Limit top-level navigation to HTTPS Google Photos and exact sign-in origins confirmed during qualification. Enforce certificate checks and retain the browser sandbox. Deny new windows, downloads and device permissions, and keep remote debugging off. Apply the [viewer trust boundary](../software-architecture.md#trust-boundaries). The owner enters credentials on the Google page. Treat an unsupported or refused sign-in as a blocker and record it for the owner. App-initiated Google OAuth authorization is outside this milestone and Google excludes developer-controlled embedded browsers for that flow. [Google OAuth policy](https://developers.google.com/identity/protocols/oauth2/policies#use-secure-browsers)

## Verified observation

1. Define typed outcomes for signed out, account unclear, wrong context, waiting for a stable item, verified item and unavailable viewer. The port returns a local account binding when verified, an opaque item ID, media kind when known and the main-timeline context. Resolve identity through account evidence qualified on the target Mac. Keep display names, account picker positions and profile names as presentation hints only.
2. Read only the necessary fields from the allowed Photos origin in an isolated script world. Run no probes on sign-in pages. Check committed origin and viewer context at dispatch and completion. Correlate replies with the request ID and an epoch invalidated by navigation, renderer loss and account changes. Validate bounded field types, lengths and route/identifier agreement. Strip any credentials or signed links before results leave the desktop adapter.
3. Present an explicit account confirmation step for unclear evidence before enabling a future update. A confirmation identifies the intended local account for the current context. It expires on context or account change and cannot override evidence of a different account. If the adapter cannot detect changes reliably enough to bind a job, keep that context ineligible for Update library.
4. Qualify the adapter with synthetic pages and owner-operated target-Mac sessions. Record only sanitized results and selectors proven by fixtures. Treat page layout, localized labels and sign-in behavior as compatibility surfaces. [Existing viewer research](../archive/research/p1-m1/google-photos.md#what-worked-in-bu)

## Delivery to Update library

Define the observation type and synthetic viewer fixtures first. Connect the existing **Open Google Photos** action through the desktop adapter once the dependency is approved. Invalidate the current observation immediately when account, origin, route or renderer state changes. Hand [P1-M10](milestone-10-update-library-architecture.md#job-and-viewer-boundary) only a verified account binding and item ID, with the current context for validation. Browser session restoration alone leaves the observation unverified until the adapter establishes it again. Record the actual target-Mac outcome, including any sign-in or identity blocker.
