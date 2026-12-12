import QtQuick
import QtQuick.Controls.Fusion
import AgenticGraphRag

ApplicationWindow {
    id: root

    width: 700
    height: 500
    minimumWidth: 420
    minimumHeight: 360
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

    onClosing: controller.close()

    SearchController {
        id: controller
    }

    FindPhotos {
        anchors.fill: parent
        labels: controller.labels
        selectedIndex: controller.selectedIndex
        hasNext: controller.hasNext
        searchStatus: controller.status
        onSearchRequested: query => controller.submit(query)
        onNextRequested: controller.loadNext()
        onRowSelected: index => controller.selectRow(index)
    }
}
