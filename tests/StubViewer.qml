import QtQuick

/// Stands in for the viewer controller. It records events and allows only the fixture pages.
QtObject {
    property string view: JSON.stringify({state: "unavailable", host: ""})
    property bool probing: false
    property string profilePath: ""
    property string cachePath: ""
    property string script: "1"
    property var calls: []
    property bool signingIn: false
    property url expectedDownload
    property bool downloadNavigationPending: true

    function show(state: string, extra: var): void { view = JSON.stringify(Object.assign({state: state, host: "127.0.0.1"}, extra ?? {})) }
    function call(...args): void { calls = [...calls, args.join(" ")] }
    function allows(url: url): bool { return /^(http:\/\/127\.0\.0\.1:18731|https:\/\/localhost:18733)\//.test(String(url)) }
    function finishesSignIn(url: url): bool { return signingIn && String(url) === "http://127.0.0.1:18731/account-finish" }
    function loadStarted(): void { call("started") }
    function loadSucceeded(url: url): void {
        const status = JSON.parse(view)
        if (status.playbackNavigation) {
            status.playbackNavigation = ""
            view = JSON.stringify(status)
        }
        call("succeeded", url)
    }
    function loadStopped(): void { call("stopped") }
    function pageLost(): void { call("lost") }
    function routeChanged(url: url): void { call("route", url) }
    function profileFailed(): void { call("profileFailed") }
    function nextProbe(): string { return "" }
    function probed(ticket: string, reply: string): void { call("probed", ticket, reply) }
    function attachPlayback(visible: bool): void { call("playback", visible) }
    function keepDrawing(window: var): void { call("draw", window ? "window" : "none") }
    function controlUpdate(action: string): void { call("update", action) }
    function playbackCommand(): string { return "" }
    function acceptPhotoDownload(url: url): string { return "" }
    function expectsPhotoDownload(url: url): bool { return String(url) === String(expectedDownload) && String(url) !== "" }
    function awaitingDownloadNavigation(): bool { return downloadNavigationPending }
}
