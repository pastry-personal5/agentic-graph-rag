pragma ComponentBehavior: Bound

import QtQuick
import Qt.labs.platform as Native

Native.MenuBar {
    id: root

    required property MainWindow shell
    readonly property TextInput field: shell.commandWindow.activeFocusItem as TextInput
    readonly property bool inPage: shell.pageHasFocus

    function edit(command: string): void {
        if (inPage)
            shell.browser.edit(command)
        else if (command === "selectAll" && shell.timelineHasFocus)
            shell.browseController.selectAll()
        else if (command === "selectAll" && shell.searchHasFocus)
            shell.resultController.selectAll()
        else if (field)
            field[command]()
    }

    Native.Menu {
        title: qsTr("File")

        Native.MenuItem {
            text: qsTr("Settings…")
            role: Native.MenuItem.PreferencesRole
            shortcut: root.shell.menuShortcut("open_settings")
            enabled: root.shell.actionAvailable("open_settings")
            onTriggered: root.shell.runAction("open_settings")
        }
        Native.MenuItem {
            text: qsTr("Close Window")
            role: Native.MenuItem.NoRole
            shortcut: StandardKey.Close
            enabled: !root.shell.consentOpen
            onTriggered: root.shell.commandWindow.close()
        }
    }

    Native.Menu {
        title: qsTr("Edit")
        Native.MenuItem {
            text: qsTr("Undo")
            shortcut: StandardKey.Undo
            enabled: root.inPage || (root.field?.canUndo ?? false)
            onTriggered: root.edit("undo")
        }
        Native.MenuItem {
            text: qsTr("Redo")
            shortcut: StandardKey.Redo
            enabled: root.inPage || (root.field?.canRedo ?? false)
            onTriggered: root.edit("redo")
        }
        Native.MenuSeparator {}
        Native.MenuItem {
            text: qsTr("Cut")
            shortcut: StandardKey.Cut
            enabled: root.inPage || (root.field?.echoMode === TextInput.Normal && root.field.selectedText.length > 0)
            onTriggered: root.edit("cut")
        }
        Native.MenuItem {
            text: qsTr("Copy")
            shortcut: StandardKey.Copy
            enabled: root.inPage || (root.field?.echoMode === TextInput.Normal && root.field.selectedText.length > 0)
            onTriggered: root.edit("copy")
        }
        Native.MenuItem {
            text: qsTr("Paste")
            shortcut: StandardKey.Paste
            enabled: root.inPage || (root.field?.canPaste ?? false)
            onTriggered: root.edit("paste")
        }
        Native.MenuItem {
            text: qsTr("Select All")
            shortcut: StandardKey.SelectAll
            enabled: root.inPage || root.field !== null || root.shell.timelineHasFocus || root.shell.searchHasFocus
            onTriggered: root.edit("selectAll")
        }
    }

    Native.Menu {
        id: navigate
        title: qsTr("Navigate")

        Instantiator {
            model: root.shell.destinations
            delegate: Native.MenuItem {
                required property var modelData
                text: modelData.menu
                role: Native.MenuItem.NoRole
                shortcut: root.shell.menuShortcut(modelData.id)
                enabled: root.shell.actionAvailable(modelData.id)
                onTriggered: root.shell.runAction(modelData.id)
            }
            onObjectAdded: (index, item) => navigate.insertItem(index, item)
            onObjectRemoved: (index, item) => navigate.removeItem(item)
        }

        Native.MenuSeparator {}

        Native.Menu {
            id: graphMenu
            title: qsTr("Graph")
            enabled: root.shell.graphAvailable && root.shell.mainCommandsAvailable

            Instantiator {
                model: [
                    {action: "show_in_graph", label: qsTr("Show in Graph")},
                    {action: "show_in_browse", label: qsTr("Show in Browse")},
                    {action: "graph_back", label: qsTr("Back to previous root")},
                    {action: "graph_refocus", label: qsTr("Focus here")},
                    {action: "graph_expand", label: qsTr("Expand")},
                    {action: "graph_collapse", label: qsTr("Collapse")},
                    {action: "graph_rearrange", label: qsTr("Rearrange")},
                    {action: "graph_undo", label: qsTr("Reopen closed expansions")},
                    {action: "graph_zoom_in", label: qsTr("Zoom in")},
                    {action: "graph_zoom_out", label: qsTr("Zoom out")},
                    {action: "graph_fit", label: qsTr("Fit graph")},
                    {action: "graph_filters", label: qsTr("Graph filters")},
                    {action: "graph_layout_radial", label: qsTr("Radial layout")},
                    {action: "graph_layout_force_directed", label: qsTr("Force-directed layout")}
                ]
                delegate: Native.MenuItem {
                    required property var modelData
                    role: Native.MenuItem.NoRole
                    text: modelData.label
                    shortcut: root.shell.menuShortcut(modelData.action)
                    enabled: root.shell.actionAvailable(modelData.action)
                    onTriggered: root.shell.runAction(modelData.action)
                }
                onObjectAdded: (index, item) => graphMenu.insertItem(index, item)
                onObjectRemoved: (index, item) => graphMenu.removeItem(item)
            }
        }

        Native.MenuItem {
            text: qsTr("Find photos")
            role: Native.MenuItem.NoRole
            shortcut: root.shell.menuShortcut("find_photos")
            enabled: root.shell.actionAvailable("find_photos")
            onTriggered: root.shell.runAction("find_photos")
        }

        Native.MenuItem {
            text: qsTr("Ask a question")
            role: Native.MenuItem.NoRole
            shortcut: root.shell.menuShortcut("ask_a_question")
            enabled: root.shell.actionAvailable("ask_a_question")
            onTriggered: root.shell.runAction("ask_a_question")
        }

        Native.MenuItem {
            text: qsTr("Open Google Photos")
            role: Native.MenuItem.NoRole
            shortcut: root.shell.menuShortcut("open_google_photos")
            enabled: root.shell.actionAvailable("open_google_photos")
            onTriggered: root.shell.runAction("open_google_photos")
        }
        Native.MenuItem {
            text: qsTr("Close Google Photos")
            role: Native.MenuItem.NoRole
            shortcut: root.shell.menuShortcut("close_google_photos")
            enabled: root.shell.actionAvailable("close_google_photos")
            onTriggered: root.shell.runAction("close_google_photos")
        }
    }

    Native.Menu {
        title: qsTr("Job")

        Native.MenuItem {
            text: qsTr("New import")
            shortcut: root.shell.menuShortcut("new_import")
            enabled: root.shell.actionAvailable("new_import")
            onTriggered: root.shell.runAction("new_import")
        }
        Native.MenuSeparator {}
        Native.MenuItem {
            text: qsTr("Stop")
            shortcut: root.shell.menuShortcut("stop_job")
            enabled: root.shell.actionAvailable("stop_job")
            onTriggered: root.shell.runAction("stop_job")
        }
        Native.MenuItem {
            objectName: "resumeJobMenuItem"
            text: qsTr("Resume")
            shortcut: root.shell.menuShortcut("resume_job")
            enabled: root.shell.actionAvailable("resume_job")
            onTriggered: root.shell.runAction("resume_job")
        }
        Native.MenuItem {
            text: qsTr("Cancel job…")
            shortcut: root.shell.menuShortcut("cancel_job")
            enabled: root.shell.actionAvailable("cancel_job")
            onTriggered: root.shell.runAction("cancel_job")
        }
    }

    Native.Menu {
        title: qsTr("View")

        Native.MenuItem {
            text: root.shell.historicalShown ? qsTr("Hide historical records") : qsTr("Show historical records")
            shortcut: root.shell.menuShortcut("show_historical_records")
            enabled: root.shell.actionAvailable("show_historical_records")
            onTriggered: root.shell.runAction("show_historical_records")
        }
        Native.MenuSeparator {}
        Native.MenuItem {
            text: qsTr("Show Activity")
            shortcut: root.shell.menuShortcut("show_activity")
            enabled: root.shell.actionAvailable("show_activity")
            onTriggered: root.shell.runAction("show_activity")
        }
        Native.MenuItem {
            text: qsTr("Show Jobs")
            shortcut: root.shell.menuShortcut("show_jobs")
            enabled: root.shell.actionAvailable("show_jobs")
            onTriggered: root.shell.runAction("show_jobs")
        }
        Native.MenuItem {
            text: qsTr("Show Problems")
            shortcut: root.shell.menuShortcut("show_problems")
            enabled: root.shell.actionAvailable("show_problems")
            onTriggered: root.shell.runAction("show_problems")
        }
        Native.MenuItem {
            text: qsTr("Collapse bottom pane")
            shortcut: root.shell.menuShortcut("collapse_bottom_pane")
            enabled: root.shell.actionAvailable("collapse_bottom_pane")
            onTriggered: root.shell.runAction("collapse_bottom_pane")
        }
    }

    Native.Menu {
        title: qsTr("Window")

        Native.MenuItem {
            text: qsTr("Minimize")
            shortcut: "Ctrl+M"
            enabled: !root.shell.consentOpen
            onTriggered: root.shell.commandWindow.showMinimized()
        }
    }
}
