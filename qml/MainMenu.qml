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
            shell.searchController.selectAll()
        else if (field)
            field[command]()
    }

    Native.Menu {
        title: qsTr("File")

        Native.MenuItem {
            text: qsTr("Settings…")
            role: Native.MenuItem.PreferencesRole
            shortcut: StandardKey.Preferences
            enabled: root.shell.settingsAvailable
            onTriggered: root.shell.run("open_settings", null)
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
                enabled: root.shell.mainCommandsAvailable
                onTriggered: root.shell.run(modelData.id, null)
            }
            onObjectAdded: (index, item) => navigate.insertItem(index, item)
            onObjectRemoved: (index, item) => navigate.removeItem(item)
        }

        Native.MenuSeparator {}

        Native.MenuItem {
            text: qsTr("Find photos")
            role: Native.MenuItem.NoRole
            shortcut: StandardKey.Find
            enabled: root.shell.findAvailable
            onTriggered: root.shell.run("find_photos", null)
        }

        Native.MenuItem {
            text: qsTr("Open Google Photos")
            role: Native.MenuItem.NoRole
            enabled: root.shell.openBrowserAvailable
            onTriggered: root.shell.run("open_google_photos", null)
        }
        Native.MenuItem {
            text: qsTr("Close Google Photos")
            role: Native.MenuItem.NoRole
            enabled: root.shell.mainCommandsAvailable && root.shell.browserOpen
            onTriggered: root.shell.run("close_google_photos", null)
        }
    }

    Native.Menu {
        title: qsTr("Job")

        Native.MenuItem {
            text: qsTr("New import")
            enabled: root.shell.mainCommandsAvailable && root.shell.importActive && root.shell.jobsAvailable
            onTriggered: root.shell.runJob("new_import", null)
        }
        Native.MenuSeparator {}
        Native.MenuItem {
            text: qsTr("Stop")
            enabled: root.shell.mainCommandsAvailable && (root.shell.selectedJob?.actions.stop ?? false)
            onTriggered: root.shell.runJob("stop_job", root.shell.selectedJob)
        }
        Native.MenuItem {
            text: qsTr("Resume")
            // Update sessions resume from their saved item in the browser, not the queue.
            enabled: root.shell.mainCommandsAvailable && (root.shell.selectedJob?.actions.resume ?? false)
                && root.shell.selectedJob?.kind !== "update"
            onTriggered: root.shell.runJob("resume_job", root.shell.selectedJob)
        }
        Native.MenuItem {
            text: qsTr("Cancel job…")
            enabled: root.shell.mainCommandsAvailable && (root.shell.selectedJob?.actions.cancel ?? false)
            onTriggered: root.shell.runJob("cancel_job", root.shell.selectedJob)
        }
    }

    Native.Menu {
        title: qsTr("View")

        Native.MenuItem {
            text: qsTr("Show Activity")
            enabled: root.shell.mainCommandsAvailable
            onTriggered: root.shell.run("show_activity", null)
        }
        Native.MenuItem {
            text: qsTr("Show Jobs")
            enabled: root.shell.mainCommandsAvailable
            onTriggered: root.shell.run("show_jobs", null)
        }
        Native.MenuItem {
            text: qsTr("Show Problems")
            enabled: root.shell.mainCommandsAvailable
            onTriggered: root.shell.run("show_problems", null)
        }
        Native.MenuItem {
            text: qsTr("Collapse bottom pane")
            enabled: root.shell.mainCommandsAvailable && root.shell.bottomExpanded
            onTriggered: root.shell.run("collapse_bottom_pane", null)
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
