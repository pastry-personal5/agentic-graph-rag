import QtCore
import QtQuick
import "graph-labels.js" as GraphLabels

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
        property rect statisticsGeometry
        property rect activityGeometry
        property real activityTextHeight
        property real activityColumnWidth
        property real bottomHeight
        property bool bottomExpanded
        property int bottomTab
        property string listWidths
        property bool navigationCollapsed
        property bool themesFlat
        property bool graphForceLayout
        property string graphFilters: "{}"
        property real graphInspectorWidth: 400
    }

    // Keep the last windowed frame, so full screen never becomes the saved size.
    property Binding geometry: Binding {
        target: saved
        property: "geometry"
        value: Qt.rect(root.shell.x, root.shell.y, root.shell.width, root.shell.height)
        when: root.ready && root.shell.visibility === Window.Windowed
        restoreMode: Binding.RestoreNone
    }
    property Binding statistics: Binding {
        readonly property Window window: root.shell.statisticsWindow

        target: saved
        property: "statisticsGeometry"
        value: Qt.rect(window.x, window.y, window.width, window.height)
        // A window has no frame worth saving until it opens.
        when: root.ready && window.visibility === Window.Windowed
        restoreMode: Binding.RestoreNone
    }
    property Binding activity: Binding {
        readonly property Window window: root.shell.activityDetailsWindow

        target: saved
        property: "activityGeometry"
        value: Qt.rect(window.x, window.y, window.width, window.height)
        when: root.ready && window.visibility === Window.Windowed
        restoreMode: Binding.RestoreNone
    }
    property bool ready: false

    function place(window: Window, geometry: rect): void {
        if (geometry.width <= 0)
            return
        window.width = Math.max(window.minimumWidth, geometry.width)
        window.height = Math.max(window.minimumHeight, geometry.height)
        // A screen that was connected last time may be gone now. The GUI application has
        // screens, but qmllint knows only the core application type.
        const screens = Qt.application.screens // qmllint disable missing-property
        const top = Qt.point(geometry.x + geometry.width / 2, geometry.y + 1)
        if (screens.some(screen => top.x >= screen.virtualX && top.x < screen.virtualX + screen.width
                && top.y >= screen.virtualY && top.y < screen.virtualY + screen.height)) {
            window.x = geometry.x
            window.y = geometry.y
        }
    }

    Component.onCompleted: {
        const shell = root.shell
        place(shell, saved.geometry)
        place(shell.statisticsWindow, saved.statisticsGeometry)
        const details = shell.activityDetailsWindow
        place(details, saved.activityGeometry)
        if (saved.activityTextHeight > 0)
            details.textHeight = saved.activityTextHeight
        if (saved.activityColumnWidth > 0)
            details.columnWidth = saved.activityColumnWidth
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
        shell.themesFlat = saved.themesFlat
        shell.graphForceLayout = saved.graphForceLayout
        shell.graphInspectorWidth = Math.max(340, Math.min(480, saved.graphInspectorWidth))
        try {
            const filters = JSON.parse(saved.graphFilters)
            if (filters && typeof filters === "object" && !Array.isArray(filters)) {
                const predicates = Array.isArray(filters.predicates)
                    ? GraphLabels.relationKeys().filter(key => !GraphLabels.flagKeys().includes(key) && filters.predicates.includes(key)) : []
                const categories = Array.isArray(filters.categories)
                    ? GraphLabels.categoryKeys().filter(key => filters.categories.includes(key)) : []
                const restored = {predicates, categories}
                for (const key of GraphLabels.flagKeys())
                    restored[key] = filters[key] === true
                shell.graphFilters = JSON.stringify(restored)
            }
        } catch (unreadable) {
            // Keep the default filters.
        }
        saved.activityTextHeight = Qt.binding(() => details.textHeight)
        saved.activityColumnWidth = Qt.binding(() => details.columnWidth)
        saved.themesFlat = Qt.binding(() => shell.themesFlat)
        saved.graphForceLayout = Qt.binding(() => shell.graphForceLayout)
        saved.graphFilters = Qt.binding(() => shell.graphFilters)
        saved.graphInspectorWidth = Qt.binding(() => shell.graphInspectorWidth)
        saved.bottomHeight = Qt.binding(() => shell.bottomHeight)
        saved.bottomExpanded = Qt.binding(() => shell.bottomExpanded)
        saved.bottomTab = Qt.binding(() => shell.bottomTab)
        saved.listWidths = Qt.binding(() => shell.listWidths)
        saved.navigationCollapsed = Qt.binding(() => shell.navigationCollapsed)
        ready = true
    }
}
