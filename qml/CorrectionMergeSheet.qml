pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts
import "graph-labels.js" as GraphLabels

Dialog {
    id: root

    required property var response
    property var merge: null
    property var choices: ({})
    readonly property bool busy: ["loading", "saving"].includes(response.status)
    signal resolveRequested(var choices)
    signal reloadRequested()

    objectName: "correctionMergeSheet"
    parent: Overlay.overlay
    x: Math.round((parent.width - width) / 2)
    y: 64
    width: Math.min(parent.width - 48, 680)
    height: Math.min(parent.height - 96, 540)
    padding: 20
    modal: true
    popupType: Popup.Item
    closePolicy: response.status === "saving" ? Popup.NoAutoClose : Popup.CloseOnEscape
    title: qsTr("Resolve conflicting corrections")
    onOpened: cancel.forceActiveFocus()
    onResponseChanged: {
        if (response.status === "merge_ready") {
            merge = response.merge
            choices = ({})
        } else if (response.status === "merge_saved") {
            accept()
        }
    }

    function choose(id: string, side: string): void {
        const updated = Object.assign({}, choices)
        updated[id] = side
        choices = updated
    }

    function name(field: var): string {
        switch (field.field) {
        case "title": return qsTr("Title")
        case "description": return qsTr("Description")
        case "capture": return qsTr("Capture time")
        case "place": return qsTr("Place")
        default: return GraphLabels.relation(field.predicate)
        }
    }

    contentItem: ScrollView {
        id: viewport
        contentWidth: availableWidth
        clip: true

        ColumnLayout {
            width: viewport.availableWidth

            Label {
                Layout.fillWidth: true
                text: qsTr("Choose the correction to keep for each field or finding. The import can resume after you save your choices.")
                wrapMode: Text.Wrap
                visible: root.merge !== null
            }

            Repeater {
                model: root.merge?.conflicts ?? []
                delegate: ColumnLayout {
                    id: row

                    required property var modelData
                    Layout.fillWidth: true

                    Label {
                        Layout.topMargin: 8
                        font.weight: Font.DemiBold
                        text: root.name(row.modelData)
                        textFormat: Text.PlainText
                    }
                    ButtonGroup { id: alternatives }
                    RadioButton {
                        Layout.fillWidth: true
                        enabled: !root.busy
                        ButtonGroup.group: alternatives
                        text: qsTr("Library record · %1")
                            .arg(row.modelData.keep_rejected ? qsTr("Rejected · %1").arg(row.modelData.keep) : row.modelData.keep)
                        contentItem: Label {
                            leftPadding: 28
                            text: (parent as RadioButton).text
                            textFormat: Text.PlainText
                            wrapMode: Text.Wrap
                        }
                        objectName: "keepCorrectionChoice"
                        onClicked: root.choose(row.modelData.id, "keep")
                    }
                    RadioButton {
                        Layout.fillWidth: true
                        enabled: !root.busy
                        ButtonGroup.group: alternatives
                        text: qsTr("Incoming record · %1")
                            .arg(row.modelData.from_rejected ? qsTr("Rejected · %1").arg(row.modelData.from) : row.modelData.from)
                        contentItem: Label {
                            leftPadding: 28
                            text: (parent as RadioButton).text
                            textFormat: Text.PlainText
                            wrapMode: Text.Wrap
                        }
                        objectName: "sourceCorrectionChoice"
                        onClicked: root.choose(row.modelData.id, "from")
                    }
                }
            }

            Label {
                Layout.fillWidth: true
                visible: text !== ""
                wrapMode: Text.Wrap
                text: {
                    switch (root.response.status) {
                    case "loading": return qsTr("Loading conflicts…")
                    case "missing": return qsTr("No unresolved merge conflict is available.")
                    case "stale": return qsTr("The corrections changed. Close this sheet and resume the import to refresh the conflict.")
                    case "unavailable": return qsTr("Could not confirm the choices. Retry or reload the conflict.")
                    case "invalid": return qsTr("Choose one correction for every conflict.")
                    default: return ""
                    }
                }
            }
        }
    }

    footer: DialogButtonBox {
        padding: 12
        ShellButton {
            id: cancel
            enabled: root.response.status !== "saving"
            highlighted: true
            text: qsTr("Cancel")
            DialogButtonBox.buttonRole: DialogButtonBox.ActionRole
            onClicked: root.reject()
        }
        ShellButton {
            text: qsTr("Reload conflict")
            visible: root.response.status === "unavailable"
            DialogButtonBox.buttonRole: DialogButtonBox.ActionRole
            onClicked: root.reloadRequested()
        }
        ShellButton {
            objectName: "saveMergeChoices"
            text: qsTr("Save choices")
            enabled: !root.busy && root.response.status !== "stale" && root.merge !== null
                && Object.keys(root.choices).length === root.merge.conflicts.length
            DialogButtonBox.buttonRole: DialogButtonBox.ActionRole
            onClicked: root.resolveRequested(root.choices)
        }
    }
}
