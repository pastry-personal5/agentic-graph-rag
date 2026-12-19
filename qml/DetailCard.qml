pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

Pane {
    id: root

    Layout.fillWidth: true
    Layout.minimumWidth: 0
    padding: 12

    background: Rectangle {
        radius: 9
        color: root.palette.alternateBase
        border.color: root.palette.mid
    }
}
