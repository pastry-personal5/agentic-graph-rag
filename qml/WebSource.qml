import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

// A saved web passage with the page it came from. All of its text is from the web.
ColumnLayout {
    id: root

    required property var source
    signal openRequested(string url, Item button)

    objectName: "webSource"
    spacing: 2

    Label {
        objectName: "webSourceQuote"
        Layout.fillWidth: true
        text: (root.source.note ? qsTr("Background: “%1”") : qsTr("“%1”")).arg(root.source.quote)
        textFormat: Text.PlainText
        wrapMode: Text.Wrap
    }

    WebLink {
        Layout.fillWidth: true
        labelName: "webSourceTitle"
        buttonName: "webSourceLink"
        label: qsTr("%1 · %2").arg(root.source.title)
            .arg(new Date(root.source.date).toLocaleDateString(Qt.locale(), Locale.ShortFormat))
        url: root.source.address
        onOpenRequested: (url, button) => root.openRequested(url, button)
    }

    Label {
        objectName: "webSourceAddress"
        Layout.fillWidth: true
        text: root.source.address
        textFormat: Text.PlainText
        wrapMode: Text.WrapAnywhere
        maximumLineCount: 2
        elide: Text.ElideRight
        color: palette.placeholderText
        font.pixelSize: 11
    }

    WebLink {
        Layout.fillWidth: true
        visible: root.source.service === "wikipedia"
        buttonName: "webLicenceLink"
        label: qsTr("Wikipedia, CC BY-SA 4.0")
        url: "https://creativecommons.org/licenses/by-sa/4.0/"
        onOpenRequested: (url, button) => root.openRequested(url, button)
    }

    ShellButton {
        id: context
        objectName: "webSourceContext"
        checkable: true
        compact: true
        text: qsTr("Source context")
        highlighted: checked
    }

    Label {
        objectName: "webSourceExcerpt"
        Layout.fillWidth: true
        visible: context.checked
        text: root.source.excerpt
        textFormat: Text.PlainText
        wrapMode: Text.Wrap
        color: palette.placeholderText
    }
}
