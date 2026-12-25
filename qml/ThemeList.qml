pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts
import "google-accounts.js" as GoogleAccounts

/// Labels that at least two photos or videos share, with item counts. One can
/// be selected; the list pane shows its items.
FocusScope {
    id: root

    required property var controller
    required property var view
    property bool upgradeRequired: false
    property bool analyzeAvailable: false
    signal analyzeRequested(string account)
    signal layoutRequested(bool flat)
    signal organizeRequested()
    signal themeChosen()
    readonly property var themes: view.search?.themes ?? ({})
    readonly property string status: upgradeRequired ? "upgrade" : themes.status ?? "unavailable"
    readonly property bool ready: status !== "upgrade" && status !== "unavailable"
    readonly property string rowData: JSON.stringify(themes.rows ?? [])
    readonly property string accountData: JSON.stringify(view.accounts ?? [])
    readonly property var accounts: [{id: "", address: qsTr("All accounts")}].concat(JSON.parse(accountData))

    function focusList(): void {
        if (list.count > 0)
            list.forceActiveFocus()
        else
            filter.forceActiveFocus()
    }

    /// The row at the top, plus its hidden pixels / 10,000. ListView estimates
    /// its coordinates, so they don't survive a reload.
    function scrollPosition(): real {
        const index = list.indexAt(2, list.contentY + 1)
        const item = list.itemAtIndex(index)
        return item ? index + (list.contentY - item.y) / 10000 : 0
    }
    function restoreScroll(position: real): void {
        const index = Math.min(Math.floor(position), list.count - 1)
        list.forceLayout()
        list.positionViewAtIndex(index, ListView.Beginning)
        list.contentY += (position - Math.floor(position)) * 10000
        list.returnToBounds()
    }

    /// The chosen row, or -1 while the filter or a later page hides it.
    readonly property int chosenIndex: JSON.parse(rowData).findIndex(row => row.key === themes.key)

    /// Change rows in place, so that a refresh keeps the scroll position.
    function updateModel(): void {
        const rows = JSON.parse(rowData)
        for (let index = 0; index < rows.length; index++) {
            if (index < themeModel.count)
                themeModel.set(index, rows[index])
            else
                themeModel.append(rows[index])
        }
        if (themeModel.count > rows.length)
            themeModel.remove(rows.length, themeModel.count - rows.length)
    }

    function choose(index: int): void {
        if (index < 0 || index >= themeModel.count)
            return
        controller.chooseTheme(themeModel.get(index).key)
        themeChosen()
        list.positionViewAtIndex(index, ListView.Contain)
    }

    /// Open or close the chosen concept, or step to its contents or to what
    /// holds it.
    function disclose(open: bool): void {
        const rows = JSON.parse(rowData)
        const row = rows[chosenIndex]
        if (!row)
            return
        if (row.disclosure === (open ? "closed" : "open"))
            controller.toggleConcept(row.key)
        else if (open && row.disclosure === "open")
            choose(chosenIndex + 1)
        else if (!open && row.depth > 0)
            choose(rows.slice(0, chosenIndex).map(above => above.depth).lastIndexOf(row.depth - 1))
    }

    ListModel { id: themeModel }

    onRowDataChanged: updateModel()
    Component.onCompleted: updateModel()

    Accessible.role: Accessible.Pane
    Accessible.name: qsTr("Themes")

    ColumnLayout {
        anchors.fill: parent
        spacing: 8

        RowLayout {
            Layout.topMargin: 14
            Layout.leftMargin: 10
            Layout.rightMargin: 10
            spacing: 1

            Label {
                Layout.fillWidth: true
                text: qsTr("Themes")
                font.weight: Font.DemiBold
                Accessible.role: Accessible.Heading
            }

            ButtonGroup { id: layouts }

            ShellButton {
                objectName: "themeTree"
                compact: true
                text: qsTr("Tree")
                checkable: true
                ButtonGroup.group: layouts
                checked: !root.themes.flat
                highlighted: checked
                Accessible.description: qsTr("Shows themes inside their concepts")
                onClicked: root.layoutRequested(false)
            }
            ShellButton {
                objectName: "themeFlat"
                compact: true
                text: qsTr("Flat")
                checkable: true
                ButtonGroup.group: layouts
                checked: root.themes.flat === true
                highlighted: checked
                Accessible.description: qsTr("Shows themes and concepts in one list")
                onClicked: root.layoutRequested(true)
            }
        }

        ComboBox {
            objectName: "themeAccount"
            Layout.fillWidth: true
            Layout.leftMargin: 10
            Layout.rightMargin: 10
            model: GoogleAccounts.displayRows(root.accounts)
            textRole: "address"
            valueRole: "id"
            currentIndex: Math.max(0, root.accounts.findIndex(row => row.id === (root.view.account ?? "")))
            enabled: root.ready && root.accounts.length > 1
            Accessible.name: qsTr("Account")
            onActivated: root.controller.setAccount(currentValue)
        }

        ComboBox {
            objectName: "themeKind"
            Layout.fillWidth: true
            Layout.leftMargin: 10
            Layout.rightMargin: 10
            model: [
                {id: "", label: qsTr("All")},
                {id: "theme", label: qsTr("Themes")},
                {id: "activity", label: qsTr("Activities")},
                {id: "thing", label: qsTr("Things")}
            ]
            textRole: "label"
            valueRole: "id"
            currentIndex: Math.max(0, model.findIndex(row => row.id === (root.themes.kind ?? "")))
            enabled: root.ready
            Accessible.name: qsTr("Kind")
            onActivated: root.controller.setThemeKind(currentValue)
        }

        ShellField {
            id: filter
            objectName: "themeFilter"
            Layout.fillWidth: true
            Layout.leftMargin: 10
            Layout.rightMargin: 10
            implicitHeight: 32
            text: root.themes.filter ?? ""
            placeholderText: qsTr("Filter themes")
            enabled: root.ready
            Accessible.name: qsTr("Filter themes")
            Accessible.searchEdit: true
            onTextEdited: {
                root.controller.filterThemes(text)
                list.positionViewAtBeginning()
            }
            Keys.onDownPressed: root.focusList()
        }

        Label {
            objectName: "themesWaiting"
            Layout.fillWidth: true
            Layout.leftMargin: 10
            Layout.rightMargin: 10
            visible: root.themes.waiting > 0 && root.status !== "unanalyzed"
            wrapMode: Text.WordWrap
            text: root.themes.waiting === 1 ? qsTr("1 item waiting for analysis")
                : qsTr("%L1 items waiting for analysis").arg(root.themes.waiting ?? 0)
        }

        Label {
            objectName: "themesStatus"
            Layout.fillWidth: true
            Layout.leftMargin: 10
            Layout.rightMargin: 10
            visible: text !== ""
            wrapMode: Text.WordWrap
            color: palette.placeholderText
            text: {
                switch (root.status) {
                case "upgrade": return qsTr("Upgrade the local library in Import to browse by theme.")
                case "unavailable": return qsTr("Themes are unavailable until the library is ready.")
                case "loading": return qsTr("Loading themes…")
                case "updating": return qsTr("Themes are updating.")
                case "failed": return qsTr("Themes could not be loaded.")
                case "libraryEmpty": return qsTr("The library has no photos or videos yet.")
                case "undescribed": return qsTr("Items need descriptions before they can be analyzed for themes.")
                case "unanalyzed": return qsTr("Nothing is analyzed yet. Analyze finds the themes, activities and things in saved descriptions.")
                }
                if (root.themes.outOfDate)
                    return qsTr("Themes are out of date because the last read failed.")
                return root.status === "noShared" ? qsTr("No themes shared by two or more items.")
                    : root.status === "noMatch" ? qsTr("No matching themes.")
                    : root.themes.updating ? qsTr("Themes are updating.") : ""
            }
        }

        BusyIndicator {
            Layout.alignment: Qt.AlignHCenter
            visible: running
            running: root.status === "loading"
            Accessible.name: qsTr("Loading themes…")
        }

        ShellButton {
            objectName: "analyzeThemes"
            Layout.leftMargin: 10
            visible: root.ready && root.themes.waiting > 0
            enabled: root.analyzeAvailable
            compact: true
            text: qsTr("Analyze…")
            onClicked: root.analyzeRequested(root.view.account ?? "")
        }

        Label {
            objectName: "labelsWaiting"
            Layout.fillWidth: true
            Layout.leftMargin: 10
            Layout.rightMargin: 10
            visible: root.ready && root.themes.unplaced > 0
            wrapMode: Text.WordWrap
            text: root.themes.unplaced === 1 ? qsTr("1 label has no concept yet")
                : qsTr("%L1 labels have no concept yet").arg(root.themes.unplaced ?? 0)
        }

        ShellButton {
            objectName: "organizeLabels"
            actionId: "organize_labels"
            Layout.leftMargin: 10
            // Also without waiting labels, to place all again or see earlier runs.
            visible: root.ready && !["loading", "failed", "libraryEmpty", "undescribed", "unanalyzed"].includes(root.status)
            enabled: root.analyzeAvailable
            compact: true
            text: qsTr("Organize…")
            Accessible.name: qsTr("Organize labels…")
            onClicked: root.organizeRequested()
        }

        ShellButton {
            objectName: "retryThemes"
            Layout.leftMargin: 10
            visible: root.status === "failed" || root.ready && root.themes.outOfDate === true
            compact: true
            text: qsTr("Try again")
            onClicked: root.controller.retrySearch(false)
        }

        ShellButton {
            objectName: "clearThemeFilter"
            Layout.leftMargin: 10
            visible: root.status === "noMatch"
            compact: true
            text: qsTr("Clear filter")
            onClicked: {
                root.controller.filterThemes("")
                filter.forceActiveFocus()
            }
        }

        ListView {
            id: list
            objectName: "themeList"
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            focus: true
            model: themeModel
            boundsBehavior: Flickable.StopAtBounds
            keyNavigationEnabled: false
            activeFocusOnTab: count > 0
            Accessible.role: Accessible.Tree
            Accessible.name: qsTr("Themes")
            ScrollBar.vertical: ScrollBar {}

            Keys.onPressed: event => {
                if (event.key === Qt.Key_Right || event.key === Qt.Key_Left) {
                    root.disclose(event.key === Qt.Key_Right)
                    event.accepted = true
                    return
                }
                if (event.key !== Qt.Key_Down && event.key !== Qt.Key_Up)
                    return
                const at = root.chosenIndex
                root.choose(at < 0 ? 0 : at + (event.key === Qt.Key_Down ? 1 : -1))
                event.accepted = true
            }

            delegate: Item {
                id: theme
                required property int index
                required property string key
                required property string name
                required property int items
                required property int depth
                required property string disclosure
                readonly property bool selected: root.themes.key === key
                readonly property bool focused: list.activeFocus && index === Math.max(0, root.chosenIndex)
                width: ListView.view.width
                height: 28
                objectName: "theme:" + key
                Accessible.role: Accessible.TreeItem
                Accessible.name: qsTr("%1, %L2 items").arg(name).arg(items)
                Accessible.description: disclosure === "open" ? qsTr("Expanded") : disclosure === "closed" ? qsTr("Collapsed") : ""
                Accessible.selectable: true
                Accessible.selected: selected
                Accessible.onPressAction: root.choose(index)

                Rectangle {
                    anchors.fill: parent
                    anchors.leftMargin: 4
                    anchors.rightMargin: 4
                    radius: 5
                    visible: theme.selected || theme.focused || hover.hovered
                    color: theme.selected ? (list.activeFocus ? palette.highlight : palette.dark) : palette.alternateBase
                    border.width: theme.focused ? 2 : 0
                    border.color: palette.accent
                }

                HoverHandler { id: hover }

                TapHandler {
                    onTapped: {
                        list.forceActiveFocus()
                        root.choose(theme.index)
                    }
                }

                ToolTip.visible: hover.hovered && label.truncated
                ToolTip.delay: 600
                ToolTip.text: name

                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: 8 + theme.depth * 14
                    anchors.rightMargin: 12
                    spacing: 4

                    Label {
                        objectName: "disclosure"
                        Layout.preferredWidth: 14
                        Layout.fillHeight: true
                        horizontalAlignment: Text.AlignHCenter
                        verticalAlignment: Text.AlignVCenter
                        visible: !root.themes.flat
                        text: theme.disclosure === "open" ? "▾" : theme.disclosure === "closed" ? "▸" : ""
                        color: palette.placeholderText
                        Accessible.ignored: true

                        MouseArea {
                            // Takes the press, so the row does not also select.
                            anchors.fill: parent
                            anchors.margins: -3
                            enabled: theme.disclosure !== ""
                            onClicked: root.controller.toggleConcept(theme.key)
                        }
                    }

                    Label {
                        id: label
                        Layout.fillWidth: true
                        text: theme.name
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        maximumLineCount: 1
                    }

                    Label {
                        text: qsTr("%L1").arg(theme.items)
                        color: palette.placeholderText
                        font.pixelSize: 11
                    }
                }
            }
        }

        ShellButton {
            objectName: "moreThemes"
            Layout.alignment: Qt.AlignRight
            Layout.rightMargin: 10
            Layout.bottomMargin: 12
            visible: root.ready && root.themes.more === true
            compact: true
            text: qsTr("Load more")
            onClicked: root.controller.moreThemes()
        }
    }
}
