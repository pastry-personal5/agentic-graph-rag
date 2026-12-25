pragma ComponentBehavior: Bound

import QtQuick

WorkspaceViewBar {
    id: root

    required property string order
    property bool showingRemoved: false
    property bool showingThemes: false

    objectName: "browseViewBar"
    Accessible.name: qsTr("Browse views")
    selectedView: showingRemoved ? "removed" : showingThemes ? "themes" : order
    views: [
        {id: "capture", name: "browseByCaptureTime", label: qsTr("Browse by capture time"), icon: "icons/browse_time.png"},
        {id: "viewer", name: "browseByGooglePhotosOrder", label: qsTr("Browse by Google Photos order"), icon: "icons/browse_order.png"},
        {id: "themes", actionId: "browse_by_theme", name: "browseByTheme", label: qsTr("Browse by theme"), icon: "icons/browse_theme.png"},
        {id: "removed", actionId: "open_removed_items", name: "removedItemsAction", label: qsTr("Removed items"), icon: "icons/trash.png"},
    ]
}
