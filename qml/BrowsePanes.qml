pragma ComponentBehavior: Bound

import QtQuick

QtObject {
    id: panes

    required property var controller
    required property var view
    required property bool upgradeRequired
    property bool showingRemoved: false
    property bool showingThemes: false
    property var themeController: null
    property var themeView: ({})
    /// Hiding the view unloads its lists.
    property real themeScroll: 0
    property real themeItemScroll: 0
    readonly property string themeLibrary: themeView.libraryEpoch ?? ""
    onThemeLibraryChanged: {
        themeScroll = 0
        themeItemScroll = 0
    }
    property bool canRemove: false
    signal analyzeRequested(string account)
    signal themeLayoutRequested(bool flat)
    /// The setup and runs of Organize labels take the place of the item.
    property bool organizing: false
    property var conceptsSetup: ({})
    property var conceptsHistory: ({})
    property var conceptsJob: null
    property var conceptsIssues: ({})
    property var conceptsTask: null
    property int defaultLimit: 0
    signal organizeRequested()
    signal conceptsJobRequested(string id)
    signal conceptsEstimateRequested()
    signal conceptsStartRequested(bool all, string limit)
    signal moreConceptsHistoryRequested()
    signal jobCommandRequested(string command, var job)
    readonly property string chosenTheme: themeView.search?.themes?.key ?? ""
    onChosenThemeChanged: if (chosenTheme !== "") organizing = false
    onShowingThemesChanged: if (!showingThemes) organizing = false
    signal searchRequested(string text, string account)
    property bool removedRefreshPending: false
    readonly property bool removalBusy: view.removal?.busy ?? false
    property bool similarityAvailable: false
    signal timelineRequested()
    signal findSimilar(string id, string account)
    property bool graphAvailable: false
    signal showInGraph(string media, string account)
    signal correctRequested(string media, Item source)
    signal revealRequested(string media, string account, bool historical)
    property bool correctionsAvailable: false
    property bool reviewAvailable: false
    signal reviewRequested(string media)
    signal changeRequested(string change)

    function refreshRemovedItems(): void {
        if (!showingRemoved)
            return
        removedRefreshPending = removalBusy
        if (!removalBusy)
            controller.loadRemoved(false)
    }

    function chooseView(viewId: string): void {
        showingRemoved = viewId === "removed"
        showingThemes = viewId === "themes"
        if (showingRemoved)
            refreshRemovedItems()
        else {
            if (!showingThemes)
                controller.setOrder(viewId)
            timelineRequested()
        }
    }

    onShowingRemovedChanged: {
        if (!showingRemoved)
            removedRefreshPending = false
    }

    onRemovalBusyChanged: {
        if (!removalBusy && removedRefreshPending)
            Qt.callLater(refreshRemovedItems)
    }

    readonly property Component browseListPane: Component {

        BrowseTimeline {
            reviewAvailable: panes.reviewAvailable
            controller: panes.controller
        }
    }

    readonly property Component browseViewBarPane: Component {

        BrowseViewBar {
            order: panes.view.order ?? "capture"
            enabledViews: panes.view.status !== "unavailable"
            showingRemoved: panes.showingRemoved
            showingThemes: panes.showingThemes
            onChosen: viewId => panes.chooseView(viewId)
        }
    }

    readonly property Component captureDateTreePane: Component {

        CaptureDateTree {
            controller: panes.controller
            view: panes.view
        }
    }

    readonly property Component themeListPane: Component {

        ThemeList {
            controller: panes.themeController
            view: panes.themeView
            upgradeRequired: panes.upgradeRequired
            analyzeAvailable: panes.reviewAvailable
            onAnalyzeRequested: account => panes.analyzeRequested(account)
            onLayoutRequested: flat => panes.themeLayoutRequested(flat)
            onOrganizeRequested: panes.organizeRequested()
            Component.onCompleted: Qt.callLater(restoreScroll, panes.themeScroll)
            Component.onDestruction: panes.themeScroll = scrollPosition()
        }
    }

    readonly property Component themeItemsPane: Component {

        SearchResults {
            controller: panes.themeController
            view: panes.themeView
            onSearchRequested: (text, account) => panes.searchRequested(text, account)
            Component.onCompleted: Qt.callLater(restoreScroll, panes.themeItemScroll)
            Component.onDestruction: panes.themeItemScroll = scrollPosition()
        }
    }

    readonly property Component themeContentPane: Component {

        SearchContent {
            controller: panes.themeController
            view: panes.themeView
            draft: ""
            upgradeRequired: panes.upgradeRequired
            canRemove: panes.canRemove
            graphAvailable: panes.graphAvailable
            similarityAvailable: panes.similarityAvailable
            onFindSimilar: (id, account) => panes.findSimilar(id, account)
            correctionsAvailable: panes.correctionsAvailable
            reviewAvailable: panes.reviewAvailable
            onReviewRequested: media => panes.reviewRequested(media)
            onChangeRequested: change => panes.changeRequested(change)
            onCorrectRequested: (media, source) => panes.correctRequested(media, source)
            onShowInGraph: (id, account) => panes.showInGraph(id, account)
            onRevealRequested: (media, account, historical) => panes.revealRequested(media, account, historical)
        }
    }

    readonly property Component conceptsPane: Component {

        ConceptsSetup {
            setup: panes.conceptsSetup
            history: panes.conceptsHistory
            job: panes.conceptsJob
            issues: panes.conceptsIssues
            task: panes.conceptsTask
            defaultLimit: panes.defaultLimit
            available: panes.reviewAvailable
            onCloseRequested: panes.organizing = false
            onEstimateRequested: panes.conceptsEstimateRequested()
            onStartRequested: (all, limit) => panes.conceptsStartRequested(all, limit)
            onJobRequested: id => panes.conceptsJobRequested(id)
            onCommandRequested: (command, job) => panes.jobCommandRequested(command, job)
            onMoreHistoryRequested: panes.moreConceptsHistoryRequested()
        }
    }

    readonly property Component removedItemsPane: Component {

        RemovedItems {
            removal: panes.view.removal ?? ({})
            Component.onCompleted: focusBack()
            onBackRequested: {
                panes.showingRemoved = false
                panes.timelineRequested()
            }
            onMoreRequested: panes.controller.loadRemoved(true)
            onAllowRequested: id => panes.controller.allowReimport(id)
        }
    }

    readonly property Component browseDetailsPane: Component {

        BrowseDetails {
            controller: panes.controller
            upgradeRequired: panes.upgradeRequired
            graphAvailable: panes.graphAvailable
            similarityAvailable: panes.similarityAvailable
            onFindSimilar: (id, account) => panes.findSimilar(id, account)
            correctionsAvailable: panes.correctionsAvailable
            reviewAvailable: panes.reviewAvailable
            onReviewRequested: media => panes.reviewRequested(media)
            onChangeRequested: change => panes.changeRequested(change)
            onCorrectRequested: (media, source) => panes.correctRequested(media, source)
            onShowInGraph: (id, account) => panes.showInGraph(id, account)
            onRevealRequested: (media, account, historical) => panes.revealRequested(media, account, historical)
        }
    }
}
