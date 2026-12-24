pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts
import "graph-labels.js" as GraphLabels

ColumnLayout {
    id: root

    required property var claims
    property bool editable: true
    /// What the chosen type can be about, as findings of this item.
    readonly property var about: predicate.currentValue?.about ?? []
    readonly property bool needsSubject: about.length > 0
    signal edited(var claim)

    function clearDraft(): void {
        predicate.currentIndex = 0
        value.clear()
    }

    function updateDraft(): void {
        const kind = predicate.currentValue
        edited(kind ? {Add: {predicate: kind.predicate, kind: kind.kind, value: value.text.trim(),
            subject: needsSubject ? subject.currentValue ?? null : null}} : null)
    }

    ComboBox {
        id: predicate
        objectName: "correctionNewPredicate"
        Layout.fillWidth: true
        enabled: root.editable
        Accessible.name: qsTr("Type of new finding")
        textRole: "label"
        valueRole: "type"
        model: [
            {label: qsTr("Add a finding…"), type: null},
            {label: qsTr("Depicts a thing"), type: {predicate: "depicts", kind: "thing"}},
            {label: qsTr("Depicts people"), type: {predicate: "depicts", kind: "people"}},
            {label: GraphLabels.relation("shows_activity"), type: {predicate: "shows_activity", kind: "activity"}},
            {label: GraphLabels.relation("taken_during"), type: {predicate: "taken_during", kind: "event"}},
            {label: GraphLabels.relation("taken_at"), type: {predicate: "taken_at", kind: "place"}},
            {label: GraphLabels.relation("took_place_at"), type: {predicate: "took_place_at", kind: "place", about: ["taken_during event"]}},
            {label: GraphLabels.relation("located_in"), type: {predicate: "located_in", kind: "place", about: ["depicts thing", "taken_at place"]}},
            {label: GraphLabels.relation("made_by"), type: {predicate: "made_by", kind: "thing", about: ["depicts thing"]}},
            {label: GraphLabels.relation("captured_on"), type: {predicate: "captured_on", kind: "date"}},
            {label: GraphLabels.relation("has_theme"), type: {predicate: "has_theme", kind: "theme"}}
        ]
        onActivated: root.updateDraft()
    }

    ComboBox {
        id: subject
        objectName: "correctionNewSubject"
        Layout.fillWidth: true
        enabled: root.editable
        visible: root.needsSubject
        Accessible.name: predicate.currentValue?.predicate === "took_place_at" ? qsTr("Event")
            : predicate.currentValue?.predicate === "made_by" ? qsTr("Thing") : qsTr("Thing or place")
        textRole: "value"
        valueRole: "entity"
        model: root.claims.filter(claim => !claim.rejected && root.about.includes(claim.predicate + " " + claim.kind))
        onActivated: root.updateDraft()
    }

    TextField {
        id: value
        objectName: "correctionNewValue"
        Layout.fillWidth: true
        enabled: root.editable
        visible: Boolean(predicate.currentValue)
        Accessible.name: qsTr("New finding value")
        placeholderText: predicate.currentValue?.kind === "date" ? qsTr("YYYY-MM-DD") : ""
        maximumLength: 120
        onTextEdited: root.updateDraft()
    }
}
