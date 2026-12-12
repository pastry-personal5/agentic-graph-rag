pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

ScaffoldWindow {
    id: root

    required property string libraryState
    required property string libraryTarget
    readonly property bool bottomExpanded: bottom.expanded
    readonly property bool consentOpen: setup.confirmation?.visible ?? false
    readonly property bool settingsWindowActive: settings.visible && settings.active
    readonly property bool mainWindowActive: active && !settingsWindowActive
    readonly property bool mainCommandsAvailable: mainWindowActive && !consentOpen && !shuttingDown
    readonly property bool settingsAvailable: (mainWindowActive || settingsWindowActive) && !consentOpen && !shuttingDown
    readonly property Window commandWindow: settingsWindowActive ? settings : root
    property Component destinationList
    property bool foregroundRecovery: true
    property bool shuttingDown: false
    property Item settingsInvoker
    property int selectedDestination: 0
    readonly property var destinations: [
        {id: "open_search", label: qsTr("Search"), menu: qsTr("Open Search"), icon: "search", description: qsTr("Photo search will be available here.")},
        {id: "open_browse", label: qsTr("Browse"), menu: qsTr("Open Browse"), icon: "browse", description: qsTr("The library timeline will be available here.")},
        {id: "open_graph", label: qsTr("Graph"), menu: qsTr("Open Graph"), icon: "graph", description: qsTr("Graph exploration will be available here.")},
        {id: "open_import", label: qsTr("Import"), menu: qsTr("Open Import"), icon: "import", description: qsTr("Takeout import will be available here.")},
        {id: "open_update_library", label: qsTr("Update library"), menu: qsTr("Open Update library"), icon: "update", description: qsTr("Library updates will be available here.")},
        {id: "open_analyze", label: qsTr("Analyze"), menu: qsTr("Open Analyze"), icon: "analyze", description: qsTr("Photo and video analysis will be available here.")},
        {id: "open_review", label: qsTr("Review"), menu: qsTr("Open Review"), icon: "review", description: qsTr("Graph review will be available here.")}
    ]
    signal retryRequested()
    signal passwordSubmitted(string password)
    signal setupConfirmed()
    signal setupCanceled()

    function run(command: string, source: Item): void {
        if (command === "open_settings" && settingsAvailable) {
            if (mainWindowActive)
                settingsInvoker = source ?? activeFocusItem
            settings.open()
        } else if (mainCommandsAvailable) {
            const destination = destinations.findIndex(entry => entry.id === command)
            const tab = bottom.tabs.findIndex(entry => entry.show === command)
            if (destination >= 0)
                selectedDestination = destination
            else if (tab >= 0) {
                bottom.expand(tab)
                if (!source)
                    bottom.focusTab()
            } else if (command === "collapse_bottom_pane" && bottom.expanded)
                bottom.collapse()
        }
    }

    function requestRetry(): void {
        foregroundRecovery = true
        retryRequested()
    }

    function restoreMainFocus(): void {
        if (shuttingDown || settings.visible)
            return
        requestActivate()
        if (settingsInvoker?.visible && settingsInvoker.enabled)
            settingsInvoker.forceActiveFocus()
        else
            settingsButton.forceActiveFocus()
    }

    function updateRecoveryFocus(): void {
        if (libraryState === "" || libraryState === "checking")
            return
        const foreground = foregroundRecovery
        foregroundRecovery = false
        if (!mainWindowActive || shuttingDown)
            return
        if (foreground && libraryState !== "ready") {
            setup.focusRecovery(true)
        } else if (!activeFocusItem || activeFocusItem === contentItem) {
            sidebar.focusSelection()
        }
    }

    onLibraryStateChanged: Qt.callLater(updateRecoveryFocus)
    Component.onCompleted: Qt.callLater(updateRecoveryFocus)
    onClosing: {
        shuttingDown = true
        settings.close()
    }

    SettingsWindow {
        id: settings
        transientParent: root
        onClosing: Qt.callLater(root.restoreMainFocus)
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        ToolBar {
            Layout.fillWidth: true
            leftPadding: 24
            rightPadding: 24
            implicitHeight: 64
            background: Rectangle {
                color: root.sidebarSurface

                Rectangle {
                    anchors.bottom: parent.bottom
                    width: parent.width
                    height: 1
                    color: root.separatorColor
                }
            }

            RowLayout {
                anchors.fill: parent
                spacing: 10

                Rectangle {
                    Layout.preferredWidth: 34
                    Layout.preferredHeight: 34
                    radius: 10
                    color: root.selectionColor
                    border.color: root.selectionBorder
                    Accessible.ignored: true

                    Image {
                        anchors.centerIn: parent
                        width: 18
                        height: 18
                        source: "icons/graph.png"
                        sourceSize: Qt.size(48, 48)
                        Accessible.ignored: true
                    }
                }

                Label {
                    Layout.fillWidth: true
                    text: root.title
                    font.bold: true
                }

                ShellButton {
                    objectName: "openGooglePhotosButton"
                    text: qsTr("Open Google Photos")
                    icon.source: "icons/photos.png"
                    enabled: false
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 0

            Pane {
                objectName: "navigationSidebar"
                Layout.fillHeight: true
                Layout.preferredWidth: 200
                topPadding: 24
                bottomPadding: 13
                leftPadding: 14
                rightPadding: 15
                background: Rectangle {
                    color: root.sidebarSurface

                    Rectangle {
                        anchors.right: parent.right
                        width: 1
                        height: parent.height
                        color: root.separatorColor
                    }
                }

                ColumnLayout {
                    anchors.fill: parent
                    spacing: 8

                    Label {
                        Layout.leftMargin: 10
                        text: qsTr("Library")
                        color: root.mutedText
                        font.pixelSize: 12
                        font.weight: Font.DemiBold
                        Accessible.role: Accessible.Heading
                    }

                    Sidebar {
                        id: sidebar
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        entries: root.destinations
                        selectedIndex: root.selectedDestination
                        accessibleLabel: qsTr("Navigation")
                        onChosen: index => root.run(root.destinations[index].id, sidebar)
                    }

                    ShellButton {
                        id: settingsButton
                        objectName: "settingsButton"
                        Layout.fillWidth: true
                        text: qsTr("Settings")
                        quiet: true
                        icon.source: "icons/settings.png"
                        hoverEnabled: true
                        enabled: !root.consentOpen
                        onClicked: root.run("open_settings", settingsButton)

                        ToolTip {
                            parent: settingsButton
                            palette: root.palette
                            text: qsTr("Open Settings (⌘,)")
                            delay: 800
                            visible: settingsButton.hovered && root.mainCommandsAvailable
                        }
                    }
                }
            }

            ColumnLayout {
                Layout.fillWidth: true
                Layout.fillHeight: true

                Workspace {
                    objectName: "workspace"
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    visible: root.libraryState === "ready"
                    destination: root.destinations[root.selectedDestination].id
                    listContent: visible ? root.destinationList : null
                    destinationContent: Component {
                        Item {
                            ColumnLayout {
                                anchors.top: parent.top
                                anchors.topMargin: 27
                                anchors.horizontalCenter: parent.horizontalCenter
                                width: Math.min(1140, parent.width - 90)
                                spacing: 20

                                Label {
                                    text: root.destinations[root.selectedDestination].label
                                    font.pixelSize: 30
                                    font.bold: true
                                    Accessible.role: Accessible.Heading
                                }

                                Pane {
                                    Layout.fillWidth: true
                                    padding: 24
                                    background: Rectangle {
                                        radius: 10
                                        color: root.sidebarSurface
                                        border.color: root.separatorColor
                                    }

                                    Label {
                                        width: parent.width
                                        text: root.destinations[root.selectedDestination].description
                                        color: root.mutedText
                                        wrapMode: Text.WordWrap
                                    }
                                }
                            }
                        }
                    }
                }

                LibrarySetup {
                    id: setup
                    objectName: "librarySetup"
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    visible: root.libraryState !== "ready"
                    libraryState: root.libraryState
                    target: root.libraryTarget
                    automaticFocus: false
                    onRetryRequested: root.requestRetry()
                    onPasswordSubmitted: password => {
                        root.foregroundRecovery = true
                        root.passwordSubmitted(password)
                    }
                    onSetupConfirmed: {
                        root.foregroundRecovery = true
                        root.setupConfirmed()
                    }
                    onSetupCanceled: {
                        root.foregroundRecovery = true
                        root.setupCanceled()
                    }
                }
            }
        }

        BottomPane {
            id: bottom
            Layout.fillWidth: true
            Layout.preferredHeight: implicitHeight
            maximumHeight: root.height - 410
            libraryState: root.libraryState
            stateMessage: state => setup.message(state)
            onCommandRequested: command => root.run(command, bottom)
            onRecoveryRequested: setup.focusRecovery(false)
            onRecheckRequested: root.requestRetry()
        }
    }
}
