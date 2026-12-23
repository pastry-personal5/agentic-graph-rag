pragma ComponentBehavior: Bound

import QtQuick

Loader {
    id: root

    required property var bulk
    required property var controller
    readonly property bool confirmationOpen: (item as RemoveItemSheet)?.visible ?? false
    active: bulk?.count !== null && bulk?.count !== undefined
    onLoaded: (item as RemoveItemSheet).open()

    sourceComponent: RemoveItemSheet {
        target: ({
            bulk: true,
            count: root.bulk?.count ?? 0,
            elsewhere: root.bulk?.elsewhere ?? 0,
            returns: root.bulk?.returns ?? 0,
            description: root.bulk?.summary ?? ""
        })
        onAccepted: root.controller.confirmRemoval()
        onRejected: root.controller.cancelRemoval()
    }
}
