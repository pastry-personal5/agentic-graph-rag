pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts
import "graph-labels.js" as GraphLabels

RowLayout {
    id: root

    required property var view
    required property var filters
    required property bool forceLayout
    signal backRequested
    signal layoutRequested(bool force)
    signal rearrangeRequested
    signal filterToggled(string group, string key)
    signal filtersCleared

    spacing: 6

    function openFilters(): void {
        filterPopup.open()
    }

    ShellButton {
        objectName: "graphBack"
        compact: true
        enabled: root.view.back ?? false
        text: qsTr("Back")
        onClicked: root.backRequested()
    }

    Label {
        Layout.fillWidth: true
        Layout.maximumWidth: 220
        Layout.minimumWidth: 0
        visible: Boolean(root.view.root)
        text: GraphLabels.title(root.view.relationshipNodes?.[root.view.root])
        textFormat: Text.PlainText
        font.weight: Font.DemiBold
        elide: Text.ElideRight
    }

    ButtonGroup { id: layouts }

    Row {
        spacing: 1
        ShellButton {
            compact: true
            text: qsTr("Radial")
            checkable: true
            ButtonGroup.group: layouts
            checked: !root.forceLayout
            highlighted: checked
            onClicked: root.layoutRequested(false)
        }
        ShellButton {
            compact: true
            objectName: "graphForceLayout"
            text: qsTr("Force-directed")
            checkable: true
            ButtonGroup.group: layouts
            checked: root.forceLayout
            highlighted: checked
            onClicked: root.layoutRequested(true)
        }
    }

    ShellButton {
        id: filtersButton
        objectName: "graphFilters"
        compact: true
        highlighted: root.view.filtered ?? false
        readonly property int excluded: Number(root.filters.next ?? false) + Number(root.filters.similarity ?? false)
            + Number(root.filters.concepts ?? false)
            + (root.filters.predicates?.length ?? 0) + (root.filters.categories?.length ?? 0)
        text: excluded ? qsTr("Filters (%L1)").arg(excluded) : qsTr("Filters")
        onClicked: filterPopup.opened ? filterPopup.close() : root.openFilters()

        property Popup filterSheet: Popup {
            id: filterPopup
            objectName: "graphFiltersPopup"
            parent: filtersButton
            x: 0
            y: filtersButton.height + 5
            width: 320
            padding: 12
            closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutsideParent
            focus: true
            onClosed: filtersButton.forceActiveFocus()

            contentItem: ColumnLayout {
                spacing: 4

                Label {
                    text: qsTr("Relationships")
                    font.weight: Font.DemiBold
                    Accessible.role: Accessible.Heading
                }

                GridLayout {
                    columns: 2
                    columnSpacing: 8
                    rowSpacing: 0
                    Repeater {
                        model: GraphLabels.filterKeys()
                        delegate: ShellCheckBox {
                            required property string modelData
                            objectName: "graphRelation-" + modelData
                            text: GraphLabels.relation(modelData)
                            checked: GraphLabels.flagKeys().includes(modelData) ? !root.filters[modelData] : !(root.filters.predicates ?? []).includes(modelData)
                            onToggled: root.filterToggled("predicates", modelData)
                        }
                    }
                }

                Label {
                    Layout.topMargin: 7
                    text: qsTr("Entity categories")
                    font.weight: Font.DemiBold
                    Accessible.role: Accessible.Heading
                }

                GridLayout {
                    columns: 2
                    columnSpacing: 8
                    rowSpacing: 0
                    Repeater {
                        model: GraphLabels.categoryKeys()
                        delegate: ShellCheckBox {
                            required property string modelData
                            objectName: "graphCategory-" + modelData
                            text: GraphLabels.category(modelData)
                            checked: !(root.filters.categories ?? []).includes(modelData)
                            onToggled: root.filterToggled("categories", modelData)
                        }
                    }
                }

                ShellButton {
                    compact: true
                    enabled: root.view.filtered ?? false
                    text: qsTr("Clear filters")
                    onClicked: root.filtersCleared()
                }
            }
        }
    }


    ShellButton {
        compact: true
        visible: root.forceLayout
        enabled: Boolean(root.view.root)
        text: qsTr("Rearrange")
        onClicked: root.rearrangeRequested()
    }

    Item { Layout.fillWidth: true }
}
