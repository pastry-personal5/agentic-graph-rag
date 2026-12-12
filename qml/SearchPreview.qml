import QtQuick
import AgenticGraphRag

ScaffoldWindow {
    width: 1240
    height: 780
    minimumWidth: 420
    minimumHeight: 360

    onClosing: controller.close()

    SearchController {
        id: controller
    }

    FindPhotos {
        id: photos
        anchors.fill: parent
        previewPhotos: ({
            "Coast at sunrise": "preview/seongsan.jpg",
            "Mountain trail": "preview/trail.jpg",
            "Coast and lighthouse": "preview/lighthouse.jpg",
            "Garden in bloom": "preview/camellias.jpg",
            "Coast from the ferry": "preview/harbor.jpg"
        })
        labels: controller.labels
        selectedIndex: controller.selectedIndex
        hasNext: controller.hasNext
        searchStatus: controller.status
        onSearchRequested: query => controller.submit(query)
        onNextRequested: controller.loadNext()
        onRowSelected: index => controller.selectRow(index)
    }

    Shortcut {
        sequence: StandardKey.Find
        onActivated: photos.focusQuery()
    }
}
