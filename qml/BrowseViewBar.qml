pragma ComponentBehavior: Bound

import QtQuick

WorkspaceViewBar {
    id: root

    required property string order
    property bool showingRemoved: false

    objectName: "browseViewBar"
    Accessible.name: qsTr("Browse views")
    selectedView: showingRemoved ? "removed" : order
    views: [
        {id: "capture", name: "browseByCaptureTime", label: qsTr("Browse by capture time"), icon: "icons/browse_time.png"},
        {id: "viewer", name: "browseByGooglePhotosOrder", label: qsTr("Browse by Google Photos order"), icon: "icons/browse_order.png"},
        {id: "removed", name: "removedItemsAction", label: qsTr("Removed items"), icon: "icons/trash.png"},
    ]
}
