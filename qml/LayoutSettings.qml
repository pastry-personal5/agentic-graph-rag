import QtCore
import QtQuick

// Restores the main window layout, then saves each change. Create it only with
// a location: an empty one writes to the default macOS preferences.
QtObject {
    id: root

    required property MainWindow shell
    required property url location

    function sync(): void {
        saved.sync()
    }

    // Settings saves every property declared on it, so it holds only the layout.
    property Settings saved: Settings {
        id: saved

        location: root.location
        // An empty geometry or a zero height means nothing was saved yet.
        property rect geometry
        property real bottomHeight
        property bool bottomExpanded
        property int bottomTab
        property string listWidths
        property bool navigationCollapsed
    }

    // Keep the last windowed frame, so full screen never becomes the saved size.
    property Binding geometry: Binding {
        target: saved
        property: "geometry"
        value: Qt.rect(root.shell.x, root.shell.y, root.shell.width, root.shell.height)
        when: root.ready && root.shell.visibility === Window.Windowed
        restoreMode: Binding.RestoreNone
    }
    property bool ready: false

    Component.onCompleted: {
        const shell = root.shell
        const geometry = saved.geometry
        if (geometry.width > 0) {
            shell.width = geometry.width
            shell.height = geometry.height
            // A screen that was connected last time may be gone now. The GUI application has
            // screens, but qmllint knows only the core application type.
            const screens = Qt.application.screens // qmllint disable missing-property
            const top = Qt.point(geometry.x + geometry.width / 2, geometry.y + 1)
            if (screens.some(screen => top.x >= screen.virtualX && top.x < screen.virtualX + screen.width
                    && top.y >= screen.virtualY && top.y < screen.virtualY + screen.height)) {
                shell.x = geometry.x
                shell.y = geometry.y
            }
        }
        if (saved.bottomHeight > 0)
            shell.bottomHeight = saved.bottomHeight
        try {
            if (typeof JSON.parse(saved.listWidths) === "object")
                shell.listWidths = saved.listWidths
        } catch (unreadable) {
            // Keep the default widths.
        }
        shell.bottomTab = saved.bottomTab >= 0 && saved.bottomTab < 3 ? saved.bottomTab : 0
        shell.bottomExpanded = saved.bottomExpanded
        shell.navigationCollapsed = saved.navigationCollapsed
        saved.bottomHeight = Qt.binding(() => shell.bottomHeight)
        saved.bottomExpanded = Qt.binding(() => shell.bottomExpanded)
        saved.bottomTab = Qt.binding(() => shell.bottomTab)
        saved.listWidths = Qt.binding(() => shell.listWidths)
        saved.navigationCollapsed = Qt.binding(() => shell.navigationCollapsed)
        ready = true
    }
}
