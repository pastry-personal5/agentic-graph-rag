pragma ComponentBehavior: Bound

import QtQuick

QtObject {
    id: panes

    required property var controller
    required property var view
    required property bool upgradeRequired
    property bool similarityAvailable: false
    signal findSimilar(string id, string account)
    property bool graphAvailable: false
    signal showInGraph(string media, string account)

    readonly property Component browseListPane: Component {

        BrowseTimeline {
            controller: panes.controller
        }
    }

    readonly property Component browseViewBarPane: Component {

        BrowseViewBar {
            order: panes.view.order ?? "capture"
            enabledViews: panes.view.status !== "unavailable"
            onChosen: order => panes.controller.setOrder(order)
        }
    }

    readonly property Component captureDateTreePane: Component {

        CaptureDateTree {
            controller: panes.controller
            view: panes.view
        }
    }

    readonly property Component browseDetailsPane: Component {

        BrowseDetails {
            controller: panes.controller
            upgradeRequired: panes.upgradeRequired
            graphAvailable: panes.graphAvailable
            similarityAvailable: panes.similarityAvailable
            onFindSimilar: (id, account) => panes.findSimilar(id, account)
            onShowInGraph: (id, account) => panes.showInGraph(id, account)
        }
    }
}
