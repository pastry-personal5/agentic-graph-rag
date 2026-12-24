pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion

/// A photo fitted to its area. Pinch or double-click to zoom to actual size.
Flickable {
    id: root

    /// The image source and the photo's actual size in pixels.
    required property var photo
    readonly property bool ready: photo !== null && image.loaded
    /// One image pixel is one screen pixel at actual size.
    readonly property real actualWidth: (photo?.width ?? 0) / Screen.devicePixelRatio
    readonly property real actualHeight: (photo?.height ?? 0) / Screen.devicePixelRatio
    readonly property real fitted: photo ? Math.min(1, width / actualWidth, height / actualHeight) : 1
    property bool zoomed: false
    property real zoom: 1
    readonly property real shownScale: zoomed ? Math.max(fitted, Math.min(1, zoom)) : fitted

    signal zoomedIn
    /// The area kept its new size for a moment.
    signal sizeSettled

    function fit(): void { zoomed = false }

    /// Zoom while the point at `x`, `y` in the view stays in place.
    function zoomTo(scale: real, x: real, y: real): void {
        if (!ready || fitted >= 1)
            return
        const across = (contentX + x - image.x) / image.width
        const down = (contentY + y - image.y) / image.height
        const wasZoomed = zoomed
        zoom = Math.min(1, scale)
        zoomed = zoom > fitted
        contentX = Math.max(0, Math.min(contentWidth - width, image.x + across * image.width - x))
        contentY = Math.max(0, Math.min(contentHeight - height, image.y + down * image.height - y))
        if (zoomed && !wasZoomed)
            zoomedIn()
    }

    function toggle(x: real, y: real): void { zoomTo(zoomed ? 0 : 1, x, y) }

    visible: ready
    clip: true
    boundsBehavior: Flickable.StopAtBounds
    contentWidth: Math.max(width, image.width)
    contentHeight: Math.max(height, image.height)
    interactive: zoomed
    activeFocusOnTab: ready
    onWidthChanged: settle.restart()
    onHeightChanged: settle.restart()
    // A screen with another scale needs other pixels for the same size.
    Screen.onDevicePixelRatioChanged: settle.restart()
    ScrollBar.horizontal: ScrollBar {}
    ScrollBar.vertical: ScrollBar {}

    Accessible.role: Accessible.Graphic
    Accessible.name: qsTr("Photo")
    Accessible.description: fitted < 1 ? qsTr("Press Space to zoom to actual size and back.") : ""
    Keys.onSpacePressed: toggle(width / 2, height / 2)
    Keys.onLeftPressed: contentX = Math.max(0, contentX - 40)
    Keys.onRightPressed: contentX = Math.min(contentWidth - width, contentX + 40)
    Keys.onUpPressed: contentY = Math.max(0, contentY - 40)
    Keys.onDownPressed: contentY = Math.min(contentHeight - height, contentY + 40)

    Timer {
        id: settle
        interval: 300
        onTriggered: root.sizeSettled()
    }

    Image {
        id: image
        objectName: "photoImage"
        // The status is Loading again while a retained image is on screen.
        property bool loaded: false
        x: Math.max(0, (root.width - width) / 2)
        y: Math.max(0, (root.height - height) / 2)
        width: root.actualWidth * root.shownScale
        height: root.actualHeight * root.shownScale
        source: root.photo?.source ?? ""
        // The fitted image stays until the full size is ready.
        retainWhileLoading: true
        asynchronous: true
        cache: false
        mipmap: true
        onStatusChanged: if (status !== Image.Loading) loaded = status === Image.Ready
        Accessible.ignored: true
    }

    PinchHandler {
        id: pinch
        target: null
        onScaleChanged: delta => {
            const at = root.contentItem.mapToItem(root, centroid.position)
            root.zoomTo(root.shownScale * delta, at.x, at.y)
        }
    }
    TapHandler {
        onDoubleTapped: point => {
            const at = root.contentItem.mapToItem(root, point.position)
            root.toggle(at.x, at.y)
        }
    }
    Rectangle {
        parent: root
        anchors.fill: parent
        visible: root.activeFocus
        color: "transparent"
        border.width: 2
        border.color: root.palette.accent
    }
}
