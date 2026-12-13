pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

Item {
    id: root

    required property string libraryState
    required property string target
    property bool automaticFocus: true

    function focusRecovery(openConsent: bool): void {
        if (!visible || checking)
            return
        if (needsConsent) {
            continueButton.forceActiveFocus()
            if (openConsent)
                confirmation?.open()
        } else
            retryButton.forceActiveFocus()
    }

    readonly property bool needsConsent: ["initialize", "confirm"].includes(root.libraryState)
    readonly property bool checking: root.libraryState === "checking" || root.libraryState === ""
    readonly property LibraryConfirmation confirmation: consentLoader.status === Loader.Ready
        ? consentLoader.item as LibraryConfirmation : null

    signal retryRequested()
    signal setupConfirmed()
    signal setupCanceled()

    function message(state: string): string {
        switch (state) {
        case "": case "checking":
            return qsTr("Checking the local Neo4j service…")
        case "password":
            return qsTr("Add your Neo4j password to config/global_config.yaml, then retry.")
        case "credentials":
            return qsTr("Neo4j rejected the username or password. Correct them in config/global_config.yaml, then retry.")
        case "initialize":
            return qsTr("This database is empty. Initialize it to create the library.")
        case "confirm":
            return qsTr("A compatible library is available. Confirm that this is the library you want to use.")
        case "ready":
            return qsTr("Library connected")
        case "canceled":
            return qsTr("Setup was canceled. Retry when you’re ready to open the library.")
        case "permissions":
            return qsTr("Check ownership and permissions for Neo4j’s data, logs, and any TLS key, then retry.")
        case "peer":
            return qsTr("The configured Neo4j process could not be verified. Check the service, run directory, and endpoint.")
        case "endpoint":
            return qsTr("Set the Neo4j host to an IPv4 loopback address in config/global_config.yaml, then retry.")
        case "certificate":
            return qsTr("Neo4j’s TLS connection could not be verified. Check the configured HTTPS port and pinned certificate.")
        case "authentication_disabled":
            return qsTr("Enable authentication in Neo4j, restart the service, and retry.")
        case "database":
            return qsTr("Check that the configured standard database is online, then retry.")
        case "server_version":
            return qsTr("Use Neo4j Community 2026.11.0 for this version of the app.")
        case "occupied":
            return qsTr("The database contains data or schema the app cannot initialize. Choose a dedicated database for first use.")
        case "wrong_library":
            return qsTr("The database does not match the saved library. Reopen the original service and database.")
        case "unsupported_schema":
            return qsTr("Use an app version that supports this library’s schema.")
        case "required_index":
            return qsTr("A required library constraint or index is unavailable. Check schema and index health in Neo4j, then retry.")
        case "settings":
            return qsTr("Check the settings in config/global_config.yaml. Put the password in quotes, and allow only your account to read the file. Also check access to the app’s settings folder, then retry.")
        case "busy":
            return qsTr("Another app instance is checking or initializing the library. Wait for it to finish, then retry.")
        case "unavailable":
            return qsTr("Start the configured local Neo4j service, then retry.")
        default:
            return qsTr("Neo4j could not complete the library check. Check the service and Query API, then retry.")
        }
    }

    ColumnLayout {
        anchors.left: parent.left
        anchors.top: parent.top
        anchors.leftMargin: Math.min(45, root.width / 12)
        anchors.topMargin: 27
        width: Math.min(576, root.width - 2 * anchors.leftMargin)
        spacing: 20

        Label {
            text: qsTr("Local library")
            font.pixelSize: 30
            font.bold: true
            Accessible.role: Accessible.Heading
        }

        Pane {
            id: recoveryCard

            Layout.fillWidth: true
            padding: 17
            background: Rectangle {
                radius: 12
                color: recoveryCard.palette.alternateBase
                border.color: recoveryCard.palette.mid
            }

            ColumnLayout {
                width: recoveryCard.availableWidth
                spacing: 11

                Label {
                    Layout.fillWidth: true
                    text: root.message(root.libraryState)
                    textFormat: Text.PlainText
                    wrapMode: Text.WordWrap
                    Accessible.role: Accessible.StaticText
                }

                Label {
                    visible: root.target.length > 0
                    Layout.fillWidth: true
                    text: root.target
                    color: recoveryCard.palette.placeholderText
                    textFormat: Text.PlainText
                    wrapMode: Text.Wrap
                }

                RowLayout {
                    ShellButton {
                        id: retryButton

                        objectName: "retryLibrary"
                        visible: !root.checking && !root.needsConsent
                        text: root.libraryState === "ready" ? qsTr("Recheck") : qsTr("Retry")
                        onClicked: root.retryRequested()
                        onVisibleChanged: {
                            if (visible && root.automaticFocus)
                                Qt.callLater(() => {
                                    if (retryButton.visible)
                                        retryButton.forceActiveFocus()
                                })
                        }
                    }

                    ShellButton {
                        id: continueButton
                        objectName: "continueLibrarySetup"
                        visible: root.needsConsent
                        text: qsTr("Continue…")
                        onClicked: root.confirmation?.open()
                    }
                }
            }
        }
    }

    Loader {
        id: consentLoader

        anchors.fill: parent
        active: root.needsConsent
        sourceComponent: LibraryConfirmation {
            parent: root
            initialize: root.libraryState === "initialize"
            target: root.target
            onAccepted: root.setupConfirmed()
            onRejected: root.setupCanceled()
        }
        onLoaded: {
            if (root.automaticFocus)
                root.confirmation.open()
        }
    }
}
