pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

Dialog {
    id: root

    required property var response
    property string focusedClaim: ""
    property var snapshot: null
    property var claimChanges: ({})
    readonly property bool busy: ["loading", "saving"].includes(response.status)
    readonly property bool frozen: response.status === "unavailable" && snapshot !== null
    readonly property bool editable: snapshot !== null && !busy && !frozen && !["stale", "missing"].includes(response.status)
    readonly property var fieldChanges: snapshot ? [
        ["Title", titleInput.text, snapshot.title], ["Description", descriptionInput.text, snapshot.description],
        ["Capture", captureInput.text, snapshot.capture], ["Place", placeInput.text, snapshot.place]
    ].filter(field => field[1].trim() !== (field[2] ?? ""))
        .map(field => {
            const edit = {}
            edit[field[0]] = field[1].trim()
            return edit
        }) : []
    readonly property var allChanges: fieldChanges.concat(Object.values(claimChanges).filter(Boolean))
    readonly property bool validDraft: allChanges.length > 0 && allChanges.every(change => {
        if (change.Add)
            return change.Add.value && (change.Add.predicate !== "took_place_at" || change.Add.subject)
        if (change.Replace)
            return change.Replace.value
        if (change.Rename)
            return change.Rename.name
        return Object.values(change)[0] !== ""
    })

    signal saveRequested(var changes)
    signal reloadRequested()

    objectName: "correctionSheet"
    parent: Overlay.overlay
    x: Math.round((parent.width - width) / 2)
    y: 64
    width: Math.min(parent.width - 48, 640)
    height: Math.min(parent.height - 96, 710)
    padding: 20
    modal: true
    popupType: Popup.Item
    focus: true
    closePolicy: response.status === "saving" ? Popup.NoAutoClose : Popup.CloseOnEscape
    title: qsTr("Correct details")

    onOpened: cancel.forceActiveFocus()
    onResponseChanged: {
        if (response.status === "ready") {
            snapshot = response.snapshot
            titleInput.text = snapshot.title ?? ""
            descriptionInput.text = snapshot.description ?? ""
            captureInput.text = snapshot.capture ?? ""
            placeInput.text = snapshot.place ?? ""
            newClaim.clearDraft()
            claimChanges = ({})
        } else if (response.status === "saved") {
            accept()
        }
    }

    function setClaim(id: string, change: var): void {
        const edits = Object.assign({}, claimChanges)
        edits[id] = change
        claimChanges = edits
    }

    contentItem: ScrollView {
        id: viewport
        contentWidth: availableWidth
        clip: true

        ColumnLayout {
            width: viewport.availableWidth
            spacing: 10
            visible: root.snapshot !== null

            Label { text: qsTr("Title") }
            TextField {
                id: titleInput
                objectName: "correctionTitle"
                Layout.fillWidth: true
                enabled: root.editable
                maximumLength: 160
                Accessible.name: qsTr("Title")
            }

            Label { text: qsTr("Description") }
            TextArea {
                id: descriptionInput
                objectName: "correctionDescription"
                Layout.fillWidth: true
                Layout.minimumHeight: 62
                enabled: root.editable
                wrapMode: TextEdit.Wrap
                textFormat: TextEdit.PlainText
                Accessible.name: qsTr("Description")
            }

            Label { text: qsTr("Capture time") }
            TextField {
                id: captureInput
                objectName: "correctionCapture"
                Layout.fillWidth: true
                enabled: root.editable
                maximumLength: 40
                placeholderText: qsTr("YYYY-MM-DD or YYYY-MM-DDTHH:MM:SS+09:00")
                Accessible.name: qsTr("Capture time")
            }
            Label {
                Layout.fillWidth: true
                visible: root.response.field === "capture"
                text: qsTr("Enter a valid capture date or time. Add an offset to specify the exact instant.")
                wrapMode: Text.Wrap
            }

            Label { text: qsTr("Place") }
            TextField {
                id: placeInput
                objectName: "correctionPlace"
                Layout.fillWidth: true
                enabled: root.editable
                maximumLength: 240
                Accessible.name: qsTr("Place")
            }

            Label {
                Layout.topMargin: 8
                font.weight: Font.DemiBold
                text: qsTr("Findings")
                Accessible.role: Accessible.Heading
            }

            Repeater {
                model: root.snapshot?.claims ?? []
                delegate: CorrectionClaimEditor {
                    required property var modelData
                    Layout.fillWidth: true
                    claim: modelData
                    editable: root.editable
                    onEdited: change => root.setClaim(claim.id, change)
                    Component.onCompleted: {
                        if (claim.id === root.focusedClaim)
                            Qt.callLater(() => {
                                const contents = viewport.contentItem
                                if (contents)
                                    contents.contentY = Math.max(0, y - 8)
                            })
                    }
                }
            }

            CorrectionNewClaim {
                id: newClaim
                Layout.fillWidth: true
                claims: root.snapshot?.claims ?? []
                editable: root.editable
                onEdited: change => root.setClaim("", change)
            }
        }
    }

    footer: ColumnLayout {
        Label {
            Layout.fillWidth: true
            Layout.leftMargin: 20
            Layout.rightMargin: 20
            visible: text !== ""
            wrapMode: Text.Wrap
            text: {
                switch (root.response.status) {
                case "loading": return qsTr("Loading details…")
                case "saving": return qsTr("Saving corrections…")
                case "stale": return qsTr("This item changed. Reload its current details before editing again.")
                case "missing": return qsTr("This item is no longer available.")
                case "unavailable": return root.frozen ? qsTr("Save could not be confirmed. Retry the same corrections.") : qsTr("Details could not be loaded.")
                case "invalid":
                    if (root.response.field === "capture")
                        return ""
                    if (root.response.field === "claim" || root.response.field === "entity")
                        return qsTr("Check the finding value and selected entity.")
                    return qsTr("Check the length and contents of the edited fields.")
                default: return ""
                }
            }
        }

        DialogButtonBox {
            Layout.fillWidth: true
            padding: 12
            Keys.onReturnPressed: if (cancel.enabled) root.reject()
            Keys.onEnterPressed: if (cancel.enabled) root.reject()

            ShellButton {
                id: cancel
                objectName: "cancelCorrection"
                enabled: root.response.status !== "saving"
                text: qsTr("Cancel")
                highlighted: true
                DialogButtonBox.buttonRole: DialogButtonBox.ActionRole
                onClicked: root.reject()
            }

            ShellButton {
                objectName: "reloadCorrection"
                visible: root.response.status === "stale" || root.response.status === "unavailable" && !root.snapshot
                text: qsTr("Reload details")
                DialogButtonBox.buttonRole: DialogButtonBox.ActionRole
                onClicked: root.reloadRequested()
            }

            ShellButton {
                objectName: "saveCorrection"
                text: root.frozen ? qsTr("Retry save") : qsTr("Save corrections")
                visible: root.snapshot !== null && !["stale", "missing"].includes(root.response.status)
                enabled: !root.busy && root.validDraft
                DialogButtonBox.buttonRole: DialogButtonBox.ActionRole
                onClicked: root.saveRequested(root.allChanges)
            }
        }
    }
}
