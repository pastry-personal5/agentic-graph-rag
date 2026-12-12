import QtQuick
import AgenticGraphRag

ScaffoldWindow {
    width: 700
    height: 500
    minimumWidth: 420
    minimumHeight: 360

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
