pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion

Slider {
    id: root

    required property bool verticalResize
    signal resized(real requestedSize)

    // Slider provides the accessible range and value. The drag area moves the
    // divider by a relative distance instead of seeking on its decorative line.
    stepSize: 24
    orientation: verticalResize ? Qt.Vertical : Qt.Horizontal
    focusPolicy: Qt.StrongFocus
    padding: 0
    background: Rectangle {
        anchors.centerIn: parent
        width: root.verticalResize ? root.width : emphasized ? 3 : 1
        height: root.verticalResize ? emphasized ? 3 : 1 : root.height
        readonly property bool emphasized: root.activeFocus || area.containsMouse || area.pressed
        color: emphasized ? root.palette.accent : root.palette.mid
    }
    handle: Item { Accessible.ignored: true }
    Accessible.onIncreaseAction: resized(value + stepSize)
    Accessible.onDecreaseAction: resized(value - stepSize)
    onMoved: resized(value)
    Keys.onPressed: event => {
        const increase = verticalResize ? Qt.Key_Up : Qt.Key_Right
        const decrease = verticalResize ? Qt.Key_Down : Qt.Key_Left
        if (event.key === increase || event.key === decrease) {
            resized(value + (event.key === increase ? stepSize : -stepSize))
            event.accepted = true
        }
    }

    MouseArea {
        id: area
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: root.verticalResize ? Qt.SizeVerCursor : Qt.SizeHorCursor
        property real startPosition: 0
        property real startSize: 0

        function position(mouse: var): real {
            const point = area.mapToItem(null, mouse.x, mouse.y)
            return root.verticalResize ? -point.y : point.x
        }

        onPressed: mouse => {
            root.forceActiveFocus(Qt.MouseFocusReason)
            startSize = root.value
            startPosition = position(mouse)
        }
        onPositionChanged: mouse => {
            if (pressed)
                root.resized(startSize + position(mouse) - startPosition)
        }
    }
}
