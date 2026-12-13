pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts
import QtWebEngine

/// The embedded Google Photos page. The controller decides where it may go
/// and what it shows.
FocusScope {
    id: root

    required property var controller
    required property url startUrl
    /// The library's accounts cannot be read until it is upgraded.
    property bool upgradeRequired: false
    property color surface: palette.window
    property color separatorColor: palette.mid
    readonly property var status: JSON.parse(controller.view)
    readonly property WebEngineView page: pageLoader.item as WebEngineView
    readonly property bool pageHasFocus: page?.activeFocus ?? false
    property string blockedHost: ""
    property WebEngineProfile profile: null
    signal closeRequested()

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
        const address = status.address ?? ""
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
            return qsTr("The signed-in account could not be identified.")
        case "account_not_in_library":
            return (upgradeRequired ? qsTr("Upgrade the local library in Import to look for %1.")
                : qsTr("%1 has no imported items in this library.")).arg(address)
        case "no_item":
            return qsTr("Signed in as %1. Open a photo or video to choose where an update starts.").arg(address)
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

    Connections {
        target: root.profile
        function onDownloadRequested(download: var): void { download.cancel() }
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
                        text: root.message()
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
                switch (info.status) {
                case WebEngineView.LoadStartedStatus:
                    root.controller.loadStarted()
                    break
                case WebEngineView.LoadSucceededStatus:
                    root.controller.loadSucceeded(url)
                    break
                case WebEngineView.LoadStoppedStatus:
                    root.controller.loadStopped()
                    break
                default:
                    root.controller.pageLost()
                }
            }
            onRenderProcessTerminated: root.controller.pageLost()

            onNavigationRequested: request => {
                if (!request.isMainFrame)
                    return
                if (root.controller.allows(request.url)) {
                    root.blockedHost = ""
                } else {
                    // Reject first. Qt leaves the address empty if it cannot parse it, and URL() throws on that.
                    request.reject()
                    if (root.controller.finishesSignIn(request.url)) {
                        root.blockedHost = ""
                        // Let Qt finish the refused navigation first.
                        Qt.callLater(() => { url = root.startUrl })
                        return
                    }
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
