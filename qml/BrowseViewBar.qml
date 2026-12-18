pragma ComponentBehavior: Bound

import QtQuick

WorkspaceViewBar {
    id: root

    required property string order

    objectName: "browseViewBar"
    Accessible.name: qsTr("Browse views")
    selectedView: order
    views: [
        {id: "capture", name: "browseByCaptureTime", label: qsTr("Browse by capture time"), icon: "icons/browse_time.png"},
        {id: "viewer", name: "browseByGooglePhotosOrder", label: qsTr("Browse by Google Photos order"), icon: "icons/browse_order.png"},
    ]
}
