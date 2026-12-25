pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts
import "google-accounts.js" as GoogleAccounts

/// Accounts, years, months and days with item counts. Several nodes can be
/// selected; the list pane shows their union.
FocusScope {
    id: root

    required property var controller
    required property var view
    readonly property var rows: view.dateTree ?? []
    readonly property string everything: "////"
    readonly property var selectedKeys: (view.dateNodes ?? []).length > 0 ? view.dateNodes : [everything]
    property var expanded: ({[everything]: true})
    property string anchorKey: ""
    property string focusKey: ""
    readonly property var visibleRows: {
        const shown = []
        let hiddenBelow = -1
        for (const row of rows) {
            if (hiddenBelow >= 0 && row.depth > hiddenBelow)
                continue
            hiddenBelow = !row.leaf && !expanded[row.key] ? row.depth : -1
            shown.push(row)
        }
        return shown
    }

    function label(row: var): string {
        if (row.depth === 0)
            return row.account ? GoogleAccounts.display(row.address ?? row.account) : qsTr("All accounts")
        if (row.unknown)
            return qsTr("Unknown capture time")
        if (row.day)
            return new Date(row.year, row.month - 1, row.day).toLocaleDateString(Qt.locale(), Locale.ShortFormat)
        if (row.month)
            return Qt.locale().standaloneMonthName(row.month - 1, Locale.LongFormat)
        return String(row.year)
    }

    /// Words for one node in the confirmation sheet, such as "March 2021".
    function summary(row: var): string {
        let text = row.depth === 0 ? label(row)
            : row.month && !row.day ? qsTr("%1 %2").arg(label(row)).arg(row.year)
            : label(row)
        if (row.account && row.depth > 0)
            text = qsTr("%1 · %2").arg(GoogleAccounts.display(row.address ?? row.account)).arg(text)
        return text
    }

    function choose(key: string, toggle: bool, extend: bool): void {
        let keys
        if (extend && anchorKey !== "") {
            const keysShown = visibleRows.map(row => row.key)
            const from = keysShown.indexOf(anchorKey)
            const to = keysShown.indexOf(key)
            keys = from < 0 || to < 0 ? [key] : keysShown.slice(Math.min(from, to), Math.max(from, to) + 1)
        } else if (toggle) {
            keys = selectedKeys.filter(selected => selected !== everything)
            keys = keys.includes(key) ? keys.filter(selected => selected !== key) : keys.concat([key])
            anchorKey = key
        } else {
            keys = [key]
            anchorKey = key
        }
        focusKey = key
        controller.selectDateNodes(JSON.stringify(keys.includes(everything) ? [] : keys))
    }

    function toggleExpanded(key: string, all: bool): void {
        const open = !expanded[key]
        const next = Object.assign({}, expanded)
        next[key] = open
        if (all) {
            // Option-click opens or closes every node inside this one.
            const start = rows.findIndex(row => row.key === key)
            for (let i = start + 1; i < rows.length && rows[i].depth > rows[start].depth; ++i)
                next[rows[i].key] = open
        }
        expanded = next
    }

    readonly property bool canRemove: rows.some(row => selectedKeys.includes(row.key) && row.count > 0)
        && !view.bulk?.resolving

    function removeSelected(): void {
        const chosen = rows.filter(row => selectedKeys.includes(row.key))
        controller.prepareRemoval(true, chosen.map(row => summary(row)).join(", "))
    }

    Accessible.role: Accessible.Pane
    Accessible.name: qsTr("Capture date tree")

    ActionTarget {
        actionId: "remove_selected_from_library"
        // All accounts is selected by default, so from elsewhere this could offer the whole library.
        actionRow: root
        enabled: root.canRemove
        onClicked: root.removeSelected()
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: 10
            Layout.rightMargin: 6
            Layout.topMargin: 14
            Layout.bottomMargin: 14
            spacing: 4

            Label {
                Layout.fillWidth: true
                text: qsTr("Date groups")
                elide: Text.ElideRight
                font.weight: Font.DemiBold
                Accessible.role: Accessible.Heading
            }

            BitmapButton {
                id: moreButton
                objectName: "dateGroupsMoreButton"
                icon.source: "icons/more.png"
                text: qsTr("Date group actions")
                onClicked: dateMenu.popup(moreButton, 0, moreButton.height)

                Menu {
                    id: dateMenu
                    objectName: "dateGroupsMoreMenu"

                    MenuItem {
                        objectName: "removeDateGroupsAction"
                        text: qsTr("Remove selected from library…")
                        enabled: root.canRemove
                        onTriggered: root.removeSelected()
                    }
                }
            }
        }

        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 1
            color: palette.mid
        }

        ListView {
            id: tree
            objectName: "captureDateTree"
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            focus: true
            model: root.visibleRows
            boundsBehavior: Flickable.StopAtBounds
            keyNavigationEnabled: false
            activeFocusOnTab: root.visibleRows.length > 0
            Accessible.role: Accessible.Tree
            Accessible.name: qsTr("Capture date tree")
            ScrollBar.vertical: ScrollBar {}

            Keys.onPressed: event => {
                const keys = root.visibleRows.map(row => row.key)
                const at = Math.max(0, keys.indexOf(root.focusKey || root.selectedKeys[0]))
                const row = root.visibleRows[at]
                if (event.key === Qt.Key_Down || event.key === Qt.Key_Up) {
                    const next = Math.max(0, Math.min(keys.length - 1, at + (event.key === Qt.Key_Down ? 1 : -1)))
                    root.choose(keys[next], false, Boolean(event.modifiers & Qt.ShiftModifier))
                    tree.positionViewAtIndex(next, ListView.Contain)
                    event.accepted = true
                } else if (event.key === Qt.Key_Right && row && !row.leaf && !root.expanded[row.key]) {
                    root.toggleExpanded(row.key, Boolean(event.modifiers & Qt.AltModifier))
                    event.accepted = true
                } else if (event.key === Qt.Key_Left && row) {
                    if (!row.leaf && root.expanded[row.key]) {
                        root.toggleExpanded(row.key, Boolean(event.modifiers & Qt.AltModifier))
                    } else {
                        for (let i = at - 1; i >= 0; --i) {
                            if (root.visibleRows[i].depth < row.depth) {
                                root.choose(keys[i], false, false)
                                tree.positionViewAtIndex(i, ListView.Contain)
                                break
                            }
                        }
                    }
                    event.accepted = true
                }
            }

            delegate: Item {
                id: node
                required property int index
                required property var modelData
                readonly property bool selected: root.selectedKeys.includes(modelData.key)
                readonly property bool focused: tree.activeFocus
                    && (root.focusKey === modelData.key || root.focusKey === "" && index === 0)
                width: ListView.view.width
                height: 28
                objectName: "dateNode:" + modelData.key
                Accessible.role: Accessible.TreeItem
                Accessible.name: (modelData.count === 1 ? qsTr("%1, 1 item") : qsTr("%1, %L2 items"))
                    .arg(root.label(modelData)).arg(modelData.count)
                Accessible.selectable: true
                Accessible.selected: selected
                Accessible.onPressAction: root.choose(modelData.key, false, false)

                Rectangle {
                    anchors.fill: parent
                    anchors.leftMargin: 4
                    anchors.rightMargin: 4
                    radius: 5
                    visible: node.selected || node.focused || hover.hovered
                    color: node.selected ? (tree.activeFocus ? palette.highlight : palette.dark) : palette.alternateBase
                    border.width: node.focused ? 2 : 0
                    border.color: palette.accent
                }

                HoverHandler {
                    id: hover
                }

                TapHandler {
                    id: tap
                    onTapped: {
                        tree.forceActiveFocus()
                        root.choose(node.modelData.key, Boolean(tap.point.modifiers & Qt.ControlModifier),
                            Boolean(tap.point.modifiers & Qt.ShiftModifier))
                    }
                }

                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: 8 + node.modelData.depth * 14
                    anchors.rightMargin: 12
                    spacing: 4

                    Label {
                        objectName: "disclosure"
                        Layout.preferredWidth: 14
                        horizontalAlignment: Text.AlignHCenter
                        text: node.modelData.leaf ? "" : root.expanded[node.modelData.key] ? "▾" : "▸"
                        color: palette.placeholderText
                        Accessible.ignored: true

                        MouseArea {
                            // Takes the press, so the row does not also select.
                            anchors.fill: parent
                            enabled: !node.modelData.leaf
                            onClicked: mouse => root.toggleExpanded(node.modelData.key,
                                Boolean(mouse.modifiers & Qt.AltModifier))
                        }
                    }

                    Label {
                        Layout.fillWidth: true
                        text: root.label(node.modelData)
                        textFormat: Text.PlainText
                        elide: Text.ElideMiddle
                        font.weight: node.modelData.depth === 0 ? Font.DemiBold : Font.Normal
                    }

                    Label {
                        text: Number(node.modelData.count).toLocaleString(Qt.locale(), "f", 0)
                        color: palette.placeholderText
                        font.pixelSize: 11
                    }
                }
            }

            Label {
                anchors.centerIn: parent
                width: parent.width - 20
                visible: tree.count === 0
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.WordWrap
                color: palette.placeholderText
                text: root.view.status === "empty" ? qsTr("No photos or videos.") : qsTr("Loading capture dates…")
            }
        }
    }
}
