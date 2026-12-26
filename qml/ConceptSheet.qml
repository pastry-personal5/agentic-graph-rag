pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

/// Moves the chosen theme, or a name that joined the chosen concept, to another
/// concept, or to none.
Dialog {
    id: root

    required property var controller
    /// The chosen theme, as the view describes it.
    required property var theme
    readonly property var rows: [{id: "", name: qsTr("No concept"), group: false, depth: 0}].concat(JSON.parse(controller?.concepts() ?? "[]"))
    readonly property var names: theme?.names ?? []
    /// The key of the name to move.
    property string name: ""
    readonly property var named: names.find(row => row.key === name) ?? null
    readonly property string status: theme?.placing ?? ""
    property string choice: ""
    property bool tried: false

    function ask(): void {
        choose(names[0]?.key ?? "")
        open()
    }

    function choose(key: string): void {
        name = key
        // A name that no job or owner has placed starts without a choice.
        choice = named?.placement ?? "?"
        tried = false
    }

    function step(by: int): void {
        let index = rows.findIndex(row => row.id === choice)
        do
            index += by
        while (rows[index]?.group)
        if (index < 0 || index >= rows.length)
            return
        choice = rows[index].id
        list.positionViewAtIndex(index, ListView.Contain)
    }

    function save(): void {
        if (!saveButton.enabled)
            return
        tried = true
        controller.placeTheme(name, choice)
    }

    objectName: "conceptSheet"
    parent: Overlay.overlay
    x: Math.round((parent.width - width) / 2)
    y: 64
    width: 380
    height: Math.min(560, parent.height - 2 * y)
    padding: 20
    modal: true
    popupType: Popup.Item
    focus: true
    closePolicy: Popup.CloseOnEscape
    title: qsTr("Change concept of “%1”").arg(named?.name ?? "")

    onOpened: {
        list.positionViewAtIndex(Math.max(0, rows.findIndex(row => row.id === choice)), ListView.Center)
        list.forceActiveFocus()
    }
    onStatusChanged: if (status === "saved") close()
    // A refresh can find that the name is gone.
    onNamedChanged: if (visible && !named) close()

    contentItem: ColumnLayout {
        spacing: 12

        ComboBox {
            objectName: "conceptName"
            Layout.fillWidth: true
            visible: root.names.length > 1
            enabled: root.status !== "saving"
            model: root.names
            textRole: "name"
            valueRole: "key"
            currentIndex: root.names.findIndex(row => row.key === root.name)
            Accessible.name: qsTr("Label")
            onActivated: root.choose(currentValue)
        }

        ListView {
            id: list
            objectName: "conceptList"
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            focus: true
            model: root.rows
            boundsBehavior: Flickable.StopAtBounds
            keyNavigationEnabled: false
            activeFocusOnTab: true
            Accessible.role: Accessible.Tree
            Accessible.name: qsTr("Concepts")
            ScrollBar.vertical: ScrollBar {}
            Keys.onDownPressed: root.step(1)
            Keys.onUpPressed: root.step(-1)
            Keys.onReturnPressed: root.save()
            Keys.onEnterPressed: root.save()

            delegate: Item {
                id: row
                required property var modelData
                readonly property bool selected: root.choice === modelData.id
                width: ListView.view.width
                height: 28
                objectName: "concept:" + modelData.id
                Accessible.role: Accessible.TreeItem
                Accessible.name: modelData.name
                Accessible.selectable: !modelData.group
                Accessible.selected: selected
                Accessible.onPressAction: if (!modelData.group) root.choice = modelData.id

                Rectangle {
                    anchors.fill: parent
                    anchors.rightMargin: 8
                    radius: 5
                    visible: row.selected || hover.hovered && !row.modelData.group
                    color: row.selected ? (list.activeFocus ? palette.highlight : palette.dark) : palette.alternateBase
                    border.width: row.selected && list.activeFocus ? 2 : 0
                    border.color: palette.accent
                }

                HoverHandler { id: hover }

                TapHandler {
                    enabled: !row.modelData.group
                    onTapped: {
                        list.forceActiveFocus()
                        root.choice = row.modelData.id
                    }
                }

                Label {
                    anchors.fill: parent
                    anchors.leftMargin: 8 + row.modelData.depth * 16
                    anchors.rightMargin: 16
                    verticalAlignment: Text.AlignVCenter
                    text: row.modelData.name
                    elide: Text.ElideRight
                    // A group only holds other concepts.
                    color: row.modelData.group ? palette.placeholderText : palette.text
                }
            }
        }

        Label {
            objectName: "conceptError"
            Layout.fillWidth: true
            visible: root.tried && root.status === "failed"
            wrapMode: Text.WordWrap
            text: qsTr("The concept could not be saved. Try again.")
        }
    }

    footer: DialogButtonBox {
        padding: 12

        ShellButton {
            objectName: "cancelConcept"
            text: qsTr("Cancel")
            DialogButtonBox.buttonRole: DialogButtonBox.RejectRole
        }

        ShellButton {
            id: saveButton
            objectName: "saveConcept"
            text: qsTr("Change")
            highlighted: true
            enabled: root.status !== "saving" && root.choice !== "?" && root.choice !== root.named?.placement
            // Stays open until the change is saved.
            DialogButtonBox.buttonRole: DialogButtonBox.ActionRole
            onClicked: root.save()
        }
    }
}
