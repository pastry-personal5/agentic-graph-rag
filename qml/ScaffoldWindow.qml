import QtQuick
import QtQuick.Controls.Fusion

ApplicationWindow {
    id: root

    readonly property bool highContrast: Application.styleHints.accessibility.contrastPreference === Qt.HighContrast
    readonly property color sidebarSurface: "#17181f"
    readonly property color mutedText: highContrast ? "#d1d1e1" : "#b2b2c3"
    readonly property color separatorColor: highContrast ? "#777988" : "#32343f"
    readonly property color selectionColor: "#302746"
    readonly property color selectionBorder: highContrast ? "#a093bb" : "#53446e"

    width: 1500
    height: 900
    minimumWidth: 1500
    minimumHeight: 900
    visible: true
    title: qsTr("Agentic Graph RAG")

    color: "#111217"
    palette {
        window: root.color
        windowText: "#f1f0f7"
        base: "#1a1b22"
        alternateBase: root.sidebarSurface
        text: "#f1f0f7"
        button: "#20212a"
        buttonText: "#f1f0f7"
        dark: "#272832"
        mid: root.separatorColor
        midlight: root.selectionBorder
        accent: root.highContrast ? "#d6caff" : "#c2b2ff"
        highlight: root.selectionColor
        highlightedText: "#f1f0f7"
        placeholderText: root.mutedText
        disabled.buttonText: root.mutedText
        toolTipBase: root.sidebarSurface
        toolTipText: "#f1f0f7"
    }
}
