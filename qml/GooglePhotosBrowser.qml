pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts
import QtWebEngine
import "google-accounts.js" as GoogleAccounts

/// The embedded Google Photos page. The controller decides where it may go
/// and what it shows.
FocusScope {
    id: root

    required property var controller
    required property url startUrl
    /// The library's accounts cannot be read until it is upgraded.
    property bool upgradeRequired: false
    property string targetAccount: ""
    property string targetAddress: ""
    property color surface: palette.window
    property color separatorColor: palette.mid
    readonly property var status: JSON.parse(controller.view)
    readonly property WebEngineView page: pageLoader.item as WebEngineView
    readonly property bool pageHasFocus: page?.activeFocus ?? false
    property string blockedHost: ""
    property string openItemMessage: ""
    property var updateSession: null
    property var slideshow: ({state: "", seconds: 0})
    /// The default call limit and estimate for a new update.
    property var calls: ({callLimit: 10000, estimate: 0})
    property string resumeSession: ""
    readonly property bool playbackAttached: visible && page !== null
    property WebEngineDownloadRequest photoTransfer: null
    property string pendingDownloadNavigation: ""
    property bool downloadNavigationNeedsReload: false
    readonly property int storedPhotoLimit: 128 * 1024 * 1024
    readonly property bool canBeginPlayback: playbackAttached && pendingDownloadNavigation === ""
        && !downloadNavigationNeedsReload && !(status.playbackNavigation ?? "")
    onPlaybackAttachedChanged: {
        controller.attachPlayback(playbackAttached)
        if (!playbackAttached)
            cancelPhotoTransfer()
    }
    /// Google Photos settles on the next item only while the page is drawn, so
    /// keep drawing it when the window is covered or minimized.
    readonly property bool keepsDrawing: playbackAttached && Boolean(slideshow.state) && slideshow.state !== "paused"
    onKeepsDrawingChanged: controller.keepDrawing(keepsDrawing ? Window.window : null)
    Component.onDestruction: controller?.keepDrawing(null)
    readonly property string observedAccount: status.account ?? status.confirmedAccount ?? ""
    readonly property bool accountEligible: status.state === "verified" && status.imported
        || Boolean(status.confirmedAccount)
    readonly property var resumeTarget: updateSession?.updateTarget
    readonly property bool targetMatches: targetAccount === "" || observedAccount === targetAccount
    readonly property bool canResume: canBeginPlayback && accountEligible && targetMatches
        && (!updateSession?.reason?.startsWith("place_") || updateSession?.actions?.resume === true)
        && resumeSession !== "" && updateSession?.id === resumeSession
        && updateSession.state === "stopped" && observedAccount === resumeTarget?.account
        && status.item === (resumeTarget?.saved ?? resumeTarget?.start)
    readonly property bool canStart: canBeginPlayback && accountEligible && targetMatches && status.kind === "photo"

    onVisibleChanged: {
        if (!visible)
            controller.controlUpdate("stop")
    }
    property WebEngineProfile profile: null
    signal closeRequested()
    signal progressRequested(var session)
    signal analyzeRequested()

    function openSavedItem(account: string, address: string, item: string): void {
        openItemMessage = qsTr("Open the Google Photos timeline for %1, then select Open Item again.").arg(GoogleAccounts.display(address))
        if (!page || !controller.savedItemUrl)
            return
        const current = page.url
        const ticket = String(status.document) + ":" + String(status.route)
        page.runJavaScript(controller.script, WebEngineScript.ApplicationWorld, reply => {
            if (!root?.visible || String(root.page?.url) !== String(current) || typeof reply !== "string")
                return
            const destination = root.controller.savedItemUrl(current, account, item, ticket, reply)
            if (destination !== "") {
                root.openItemMessage = ""
                if (String(current) !== destination)
                    root.page.url = destination
            }
        })
    }

    function focusPage(): void {
        if (page)
            page.forceActiveFocus()
        else
            closeButton.forceActiveFocus()
    }

    /// Runs an Edit menu command in the page.
    function edit(command: string): void {
        const actions = {
            undo: WebEngineView.Undo, redo: WebEngineView.Redo, cut: WebEngineView.Cut,
            copy: WebEngineView.Copy, paste: WebEngineView.Paste, selectAll: WebEngineView.SelectAll
        }
        page?.triggerWebAction(actions[command])
    }

    function message(): string {
        if (downloadNavigationNeedsReload || status.playbackNavigation === "reload_download")
            return qsTr("The browser could not verify the photo download. Select Reload before resuming the slideshow.")
        if (status.playbackNavigation === "reload")
            return qsTr("Google Photos did not settle on the next item. Select Reload before resuming the slideshow.")
        if (openItemMessage !== "")
            return openItemMessage
        const address = GoogleAccounts.display(status.address)
        switch (status.state) {
        case "unavailable":
            return qsTr("Google Photos is unavailable. Quit other copies of the app and check folder access, then reopen the app.")
        case "load_failed":
            return qsTr("Google Photos could not be loaded. Check your connection, then select Reload.")
        case "signed_out":
            return qsTr("Sign in to Google Photos.")
        case "unsupported":
            return qsTr("The app could not read this page. Select Reload or open the item again.")
        case "account_unclear":
            return status.confirmedAddress ? qsTr("Account confirmed as %1.").arg(GoogleAccounts.display(status.confirmedAddress))
                : qsTr("The signed-in account could not be identified.")
        case "account_not_in_library":
            return (upgradeRequired ? qsTr("Upgrade the local library in Import to look for %1.")
                : qsTr("%1 has no imported items in this library.")).arg(address)
        case "no_item":
            return qsTr("Signed in as %1. Open a photo to choose where an update starts.").arg(address)
        case "wrong_context":
            return qsTr("Open this item from the main Photos timeline.")
        case "verified":
            return (status.kind === "photo" ? qsTr("%1 · Photo open")
                : status.kind === "video" ? qsTr("%1 · Video open") : qsTr("%1 · Item open")).arg(address)
        default:
            return qsTr("Checking the open page…")
        }
    }

    WebEngineProfilePrototype {
        id: prototype
        storageName: "google-photos"
        persistentStoragePath: root.controller.profilePath
        cachePath: root.controller.cachePath
        persistentPermissionsPolicy: WebEngineProfile.AskEveryTime
    }

    // Create the view only with the private profile. Qt's default one would lose the session.
    Component.onCompleted: {
        if (status.state === "unavailable")
            return
        profile = prototype.instance()
        if (profile)
            pageLoader.active = true
        else
            controller.profileFailed()
    }

    function cancelPhotoTransfer(): void {
        const transfer = photoTransfer
        photoTransfer = null
        transfer?.cancel()
    }

    function checkPhotoTransfer(): void {
        const transfer = photoTransfer
        if (!transfer)
            return
        if (!controller.photoDownloadActive()) {
            cancelPhotoTransfer()
        } else if (transfer.receivedBytes > storedPhotoLimit || transfer.receivedBytes < 0) {
            cancelPhotoTransfer()
            controller.photoDownloadFinished(false)
        } else if (transfer.isFinished || transfer.state === WebEngineDownloadRequest.DownloadInterrupted) {
            photoTransfer = null
            const succeeded = transfer.state === WebEngineDownloadRequest.DownloadCompleted
                && transfer.receivedBytes > 0
                && (transfer.totalBytes < 0 || transfer.totalBytes === transfer.receivedBytes)
            if (!succeeded)
                transfer.cancel()
            controller.photoDownloadFinished(succeeded)
        }
    }

    Connections {
        target: root.profile
        function onDownloadRequested(download: WebEngineDownloadRequest): void {
            const accept = root.playbackAttached && !root.photoTransfer && download.view === root.page
                && !download.isSavePageDownload && download.totalBytes <= root.storedPhotoLimit
                && (download.mimeType.startsWith("image/") || download.mimeType === "application/octet-stream")
            const directory = accept ? root.controller.acceptPhotoDownload(download.url) : ""
            if (directory === "") {
                download.cancel()
                return
            }
            download.downloadDirectory = directory
            download.downloadFileName = "photo"
            root.photoTransfer = download
            download.accept()
        }
    }

    Timer {
        interval: 80
        repeat: true
        running: root.playbackAttached
        onTriggered: {
            root.checkPhotoTransfer()
            if (root.pendingDownloadNavigation !== "") {
                if (!root.controller.awaitingDownloadNavigation()) {
                    root.pendingDownloadNavigation = ""
                    root.downloadNavigationNeedsReload = true
                    root.cancelPhotoTransfer()
                }
                return
            }
            if (root.downloadNavigationNeedsReload)
                return
            const command = root.controller.playbackCommand()
            if (command === "")
                return
            const request = JSON.parse(command)
            root.page?.runJavaScript(request.script, WebEngineScript.ApplicationWorld,
                reply => root?.controller?.playbackReply(request.ticket, typeof reply === "string" ? reply : ""))
        }
    }

    Timer {
        interval: 250
        repeat: true
        running: root.controller.probing
        onTriggered: {
            const ticket = root.controller.nextProbe()
            if (ticket !== "")
                root.page?.runJavaScript(root.controller.script, WebEngineScript.ApplicationWorld,
                    reply => root?.controller?.probed(ticket, typeof reply === "string" ? reply : ""))
        }
    }

    Rectangle {
        anchors.fill: parent
        color: root.surface
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        Pane {
            Layout.fillWidth: true
            topPadding: 8
            bottomPadding: 8
            leftPadding: 24
            rightPadding: 24
            background: Rectangle {
                color: root.surface

                Rectangle {
                    anchors.bottom: parent.bottom
                    width: parent.width
                    height: 1
                    color: root.separatorColor
                }
            }

            RowLayout {
                anchors.fill: parent
                spacing: 16

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2

                    Label {
                        objectName: "googlePhotosStatus"
                        Layout.fillWidth: true
                        text: !root.targetMatches ? qsTr("Switch Google Photos to %1 to start the requested update.").arg(GoogleAccounts.display(root.targetAddress)) : root.message()
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                        maximumLineCount: 2
                        elide: Text.ElideRight
                    }

                    Label {
                        objectName: "googlePhotosSite"
                        Layout.fillWidth: true
                        visible: text !== ""
                        text: root.blockedHost !== "" ? qsTr("Blocked a link to %1.").arg(root.blockedHost) : root.status.host
                        textFormat: Text.PlainText
                        color: root.palette.placeholderText
                        font.pixelSize: 12
                        elide: Text.ElideMiddle
                    }
                }

                ShellButton {
                    objectName: "reloadGooglePhotosButton"
                    text: qsTr("Reload")
                    enabled: root.page !== null
                    onClicked: {
                        root.blockedHost = ""
                        if (root.page.url.toString() === "")
                            root.page.url = root.startUrl
                        else
                            root.page.reload()
                    }
                }

                ShellButton {
                    id: closeButton
                    objectName: "closeGooglePhotosButton"
                    text: qsTr("Close Google Photos")
                    onClicked: root.closeRequested()
                }
            }
        }

        SlideshowBar {
            Layout.fillWidth: true
            visible: root.page !== null
            canStart: root.canStart
            canResume: root.canResume
            canContinue: root.canBeginPlayback && root.targetMatches
            resumeSession: root.resumeSession
            slideshow: root.slideshow
            session: root.updateSession
            onAnalyzeRequested: root.analyzeRequested()
            calls: root.calls
            onStartRequested: (seconds, resume, limit, followUp) => {
                if (root.targetMatches)
                    root.controller.startUpdate(JSON.stringify(root.status), seconds, resume, limit, followUp)
            }
            onControlRequested: action => root.controller.controlUpdate(action)
            onProgressRequested: session => root.progressRequested(session)
        }

        Loader {
            id: pageLoader
            Layout.fillWidth: true
            Layout.fillHeight: true
            active: false
            sourceComponent: pageView
        }
    }

    Component {
        id: pageView

        WebEngineView {
            objectName: "googlePhotosPage"
            profile: root.profile
            url: root.startUrl
            audioMuted: !root.visible
            backgroundColor: root.surface

            onUrlChanged: root.controller.routeChanged(url)
            onLoadingChanged: info => {
                const address = String(info.url)
                const pending = root.pendingDownloadNavigation
                root.pendingDownloadNavigation = ""
                if (pending !== "") {
                    // An attachment leaves the current document open. A regular load still invalidates it.
                    if (info.status === WebEngineView.LoadStoppedStatus && info.isDownload && address === pending)
                        return
                    root.controller.loadStarted()
                }
                switch (info.status) {
                case WebEngineView.LoadStartedStatus:
                    if (pending === "") {
                        if (root.controller.expectsPhotoDownload(info.url))
                            root.pendingDownloadNavigation = address
                        else
                            root.controller.loadStarted()
                    }
                    break
                case WebEngineView.LoadSucceededStatus:
                    const returnToPhotos = root.controller.finishesSignIn(url)
                    root.controller.loadSucceeded(url)
                    root.downloadNavigationNeedsReload = false
                    if (returnToPhotos)
                        url = root.startUrl
                    break
                case WebEngineView.LoadStoppedStatus:
                    root.controller.loadStopped()
                    break
                default:
                    root.controller.pageLost()
                }
            }
            onRenderProcessTerminated: {
                root.pendingDownloadNavigation = ""
                root.controller.pageLost()
            }

            onNavigationRequested: request => {
                if (!request.isMainFrame)
                    return
                if (root.controller.allows(request.url)) {
                    root.blockedHost = ""
                } else {
                    // Reject first. Qt leaves the address empty if it cannot parse it, and URL() throws on that.
                    request.reject()
                    const address = String(request.url)
                    root.blockedHost = (address && new URL(address).host) || qsTr("an unsupported address")
                }
            }
            // Account pages can open a new tab. Show an allowed one here instead.
            onNewWindowRequested: request => {
                if (request.userInitiated && root.controller.allows(request.requestedUrl))
                    url = request.requestedUrl
            }
            onPermissionRequested: permission => permission.deny()
            onFileSystemAccessRequested: request => request.reject()
            onRegisterProtocolHandlerRequested: request => request.reject()
            onFullScreenRequested: request => request.reject()
            onDesktopMediaRequested: request => request.cancel()
            onSelectClientCertificate: selection => selection.selectNone()
            // Page console text can contain private addresses. Qt would print it.
            onJavaScriptConsoleMessage: () => {}
        }
    }
}
