pragma ComponentBehavior: Bound

import QtQuick
import "google-accounts.js" as GoogleAccounts

ShellField {
    id: root

    required property var history
    readonly property string completion: activeFocus && !readOnly && !inputMethodComposing
        && cursorPosition === text.length && selectedText === ""
        ? GoogleAccounts.suggestion(text, history) : ""

    function normalize(): void {
        text = GoogleAccounts.display(text)
    }

    function acceptCompletion(): bool {
        if (completion === "")
            return false
        text = GoogleAccounts.display(completion)
        cursorPosition = text.length
        return true
    }

    maximumLength: 320
    inputMethodHints: Qt.ImhEmailCharactersOnly | Qt.ImhNoAutoUppercase
    placeholderText: qsTr("Gmail name or email address")
    onEditingFinished: if (!readOnly) normalize()

    Keys.onTabPressed: event => {
        event.accepted = event.modifiers === Qt.NoModifier && root.acceptCompletion()
    }
    Keys.onRightPressed: event => {
        event.accepted = event.modifiers === Qt.NoModifier && root.acceptCompletion()
    }

    Text {
        objectName: "accountCompletion"
        x: root.cursorRectangle.x
        y: root.cursorRectangle.y
        width: Math.max(0, root.width - x - root.rightPadding)
        height: root.cursorRectangle.height
        visible: root.completion !== ""
        text: root.completion.slice(root.text.length)
        textFormat: Text.PlainText
        font: root.font
        color: root.palette.placeholderText
        verticalAlignment: Text.AlignVCenter
        elide: Text.ElideRight
        Accessible.ignored: true
    }
}
