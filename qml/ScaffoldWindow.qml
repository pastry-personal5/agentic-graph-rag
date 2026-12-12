import QtQuick
import QtQuick.Controls.Fusion

ApplicationWindow {
    id: root

    width: 1500
    height: 900
    minimumWidth: 1500
    minimumHeight: 900
    visible: true
    title: qsTr("Agentic Graph RAG")

    color: "#181a1e"
    palette {
        window: root.color
        windowText: "#f2f3f5"
        base: "#22252b"
        alternateBase: "#292d35"
        text: "#f2f3f5"
        button: "#343942"
        buttonText: "#f2f3f5"
        highlight: "#345b9a"
        highlightedText: "#ffffff"
        placeholderText: "#acb2bd"
        disabled.buttonText: "#9da4b0"
    }
}
