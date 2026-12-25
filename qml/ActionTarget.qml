import QtQuick

/// Stands in for a button when only a closed menu offers an app action, so its
/// shortcut can find the action.
Item {
    property string actionId: ""
    /// As in ShellButton.
    property Item actionRow: null
    property bool actionCurrent: false
    signal clicked()

    function click(): void { clicked() }
}
