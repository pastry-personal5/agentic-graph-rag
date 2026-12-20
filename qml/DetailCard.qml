pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

Pane {
    id: root

    Layout.fillWidth: true
    Layout.minimumWidth: 0
    property bool framed: true
    padding: framed ? 12 : 0

    background: Rectangle {
        visible: root.framed
        radius: 9
        color: root.palette.alternateBase
        border.color: root.palette.mid
    }
}
