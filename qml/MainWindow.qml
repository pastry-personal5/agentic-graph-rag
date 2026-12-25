pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

ScaffoldWindow {
    id: root

    required property string libraryState
    required property string libraryTarget
    /// Sends commands to the job queue and publishes its views as JSON.
    required property var jobController
    required property var openPanel
    property var browseController: null
    property var searchController: null
    property var askController: null
    property string searchMode: "basic"
    property string askDraft: ""
    property string askAccount: ""
    property var askReference: null
    property real askScroll: 0
    property real basicSearchScroll: 0
    property var askDisclosures: ({})
    readonly property bool askActive: searchActive && searchMode === "ask" && askController !== null
    property var similarityController: null
    property bool similarityActive: false
    property real textSearchScroll: 0
    readonly property var activeSearchController: similarityActive ? similarityController : searchController
    property var graphController: null
    property bool graphForceLayout: false
    property string graphFilters: "{}"
    property real graphInspectorWidth: 400
    readonly property bool graphActive: destinations[selectedDestination].id === "open_graph"
    readonly property bool graphAvailable: libraryState === "ready" && graphController !== null && !importUpgrade
    onGraphActiveChanged: if (graphActive && graphAvailable) graphController.enter(browseView.revision ?? "")
    onGraphForceLayoutChanged: graphController?.setLayout(graphForceLayout)
    onGraphFiltersChanged: graphController?.setFilters(graphFilters)
    property string searchDraft: ""
    readonly property var searchView: activeSearchController ? JSON.parse(activeSearchController.view) : ({})
    readonly property bool searchActive: destinations[selectedDestination].id === "open_search"
    readonly property bool findAvailable: mainCommandsAvailable && libraryState === "ready"
        && searchController !== null && !importUpgrade
    property var themeController: null
    property bool themesFlat: false
    onThemesFlatChanged: themeController?.setThemesFlat(themesFlat)
    readonly property var themeView: themeController ? JSON.parse(themeController.view) : ({})
    readonly property bool themesActive: browseActive && browsePanes.showingThemes && themeController !== null
    readonly property string themeStatus: themeView.search?.status ?? ""
    onThemeStatusChanged: {
        // The items are gone, and the focus with them.
        if (themesActive && themeStatus === "gone" && !(workspace.sidePanelItem as Item)?.activeFocus)
            Qt.callLater(focusBrowse)
    }
    /// The controller behind the result list on screen.
    readonly property var resultController: themesActive ? themeController : activeSearchController
    readonly property bool searchHasFocus: mainCommandsAvailable && (themesActive || searchActive && !askActive) && !browserOpen
        && (workspace.listItem as SearchResults)?.resultsHaveFocus === true
    readonly property bool correctionsAvailable: libraryState === "ready" && !importUpgrade
        && typeof browseController?.openCorrection === "function"
    /// Every view leaves out what confirmed moves left behind until the owner shows it.
    property bool historicalShown: false
    readonly property bool historicalAvailable: libraryState === "ready" && !importUpgrade && browseController !== null
    onHistoricalShownChanged: {
        for (const view of [browseController, searchController, similarityController, themeController, graphController, askController])
            view?.setHistorical?.(historicalShown)
    }
    /// The finished import or update whose moves and copies are being confirmed.
    property string transferJob: ""
    property var transferPlace: ({})
    readonly property bool reviewingImport: importActive && importView === "history" && transferJob !== ""
        && openedImport.id === transferJob
    readonly property bool reviewingUpdate: updateActive && updateView === "history" && transferJob !== ""
        && openedUpdate.id === transferJob
    property string correctionMedia: ""
    property string correctionClaim: ""
    property string correctionJob: ""
    property Item correctionInvoker
    readonly property var correctionResult: JSON.parse(browseController?.correction ?? "{}")
    onCorrectionResultChanged: {
        if (correctionResult?.status === "idle") {
            if (correctionLoader.item)
                (correctionLoader.item as CorrectionSheet).close()
            if (correctionMergeLoader.item)
                (correctionMergeLoader.item as CorrectionMergeSheet).close()
        }
    }
    readonly property var browseView: browseController ? JSON.parse(browseController.view) : ({})
    readonly property bool statusActive: destinations[selectedDestination].id === "open_status"
    readonly property var coverageView: browseController?.statusCoverage !== undefined
        ? JSON.parse(browseController.statusCoverage) : (browseView.coverage ?? {state: "unavailable"})
    property string statusView: "overall"
    property string statusAccount: ""
    property string statusSort: "address"
    property bool statusDescending: false
    property string analysisTarget: ""
    property string indexTarget: ""
    property string updateTarget: ""
    property string updateTargetAddress: ""
    Timer {
        interval: 1500
        repeat: true
        triggeredOnStart: true
        running: root.statusActive && root.libraryState === "ready" && !root.shuttingDown
        onTriggered: root.browseController?.refreshStatus?.(false)
    }
    property var viewerController: null
    property var settingsController: null
    /// Covers the workspace while open, and keeps its page while closed.
    property bool browserOpen: false
    property bool browserLoaded: false
    property url browserStartUrl: "https://photos.google.com/?hl=en"
    property Item browserInvoker
    readonly property GooglePhotosBrowser browser: browserLoader.item as GooglePhotosBrowser
    readonly property bool pageHasFocus: mainCommandsAvailable && browserOpen && (browser?.pageHasFocus ?? false)
    readonly property bool openBrowserAvailable: mainCommandsAvailable && libraryState === "ready"
        && viewerController !== null && !browserOpen
    readonly property var queue: JSON.parse(jobController.queue)
    readonly property var activeJobs: JSON.parse(jobController.active)
    readonly property var importHistory: JSON.parse(jobController.history)
    readonly property var openedImport: JSON.parse(jobController.opened)
    readonly property var updateHistory: JSON.parse(jobController.updateHistory ?? '{"rows":[],"more":false}')
    property var geoapify: null
    readonly property bool watchingGeoapify: [openedImport.job, openedUpdate.job, ...(activeJobs.jobs ?? [])]
        .some(job => job?.reason?.startsWith("place_"))
    onWatchingGeoapifyChanged: if (watchingGeoapify) refreshGeoapify()
    function refreshGeoapify(): void {
        geoapify = JSON.parse(jobController.geoapifyUsage?.() ?? "null")
        jobController.refreshPlaceJobs?.()
    }
    Timer {
        interval: 1000
        running: root.watchingGeoapify
        repeat: true
        onTriggered: root.refreshGeoapify()
    }

    readonly property var slideshow: JSON.parse(jobController.slideshow ?? "{}")
    readonly property var openedUpdate: JSON.parse(jobController.openedUpdate ?? '{"id":"","job":null}')
    readonly property var indexHistory: JSON.parse(jobController.indexHistory ?? '{"rows":[],"more":false}')
    readonly property var indexSetup: JSON.parse(jobController.indexSetup ?? "{}")
    property string indexJobId: ""
    property string conceptsJobId: ""
    readonly property bool indexActive: destinations[selectedDestination].id === "open_index"
    readonly property var reviewHistory: JSON.parse(jobController.reviewHistory ?? '{"rows":[],"more":false}')
    readonly property var reviewSetup: JSON.parse(jobController.reviewSetup ?? "{}")
    readonly property var reviewChanges: JSON.parse(jobController.reviewChanges ?? "{}")
    readonly property bool reviewActive: destinations[selectedDestination].id === "open_review"
    property string reviewJobId: ""
    property string reviewView: "new"
    /// Items that Browse or Search passed, or null to choose by filter.
    property var reviewItems: null
    /// The change that Browse or Traverse asked to see.
    property string requestedChange: ""
    readonly property var analysisHistory: JSON.parse(jobController.analysisHistory ?? '{"rows":[],"more":false}')
    readonly property var analysisSetup: JSON.parse(jobController.analysisSetup ?? "{}")
    property string importJobId: ""
    property string importView: "photos"
    property string updateView: "new"
    property var importLimitDraft: null
    property bool importReimportDraft: true
    property var importFollowUpDraft: null
    property string analysisJobId: ""
    property string analysisView: "new"
    property bool showingAnalysisJob: false
    readonly property var importIssues: JSON.parse(jobController.issues)
    readonly property var importDuplicates: JSON.parse(jobController.duplicates)
    readonly property var importSelection: {
        // Depend on Settings' view too, so a saved default limit reaches the next job's setup.
        void settingsController?.view
        return JSON.parse(jobController.setup)
    }
    readonly property bool jobsAvailable: libraryState === "ready" && queue.state === "ready"
    readonly property bool importActive: destinations[selectedDestination].id === "open_import"
    readonly property bool updateActive: destinations[selectedDestination].id === "open_update_library"
    onUpdateActiveChanged: if (!updateActive) {
        updateTarget = ""
        updateTargetAddress = ""
    }
    readonly property bool analysisActive: destinations[selectedDestination].id === "open_analyze"
    readonly property bool browseActive: destinations[selectedDestination].id === "open_browse"
    readonly property bool timelineHasFocus: mainCommandsAvailable && browseActive && !browserOpen
        && (workspace.listItem as BrowseTimeline)?.timelineHasFocus === true
    readonly property bool importUpgrade: ["upgrade_required", "upgrading"].includes(queue.state)
    readonly property var selectedJob: !browserOpen && jobsAvailable
        ? (indexActive && openedImport.job?.kind === "index" ? openedImport.job
            : analysisActive && analysisView === "history" && openedImport.job?.kind === "analyze" ? openedImport.job
            : themesActive && browsePanes.organizing && openedImport.job?.kind === "concepts" ? openedImport.job
            : reviewActive && reviewView === "history" && openedImport.job?.kind === "review" ? openedImport.job
            : importActive && importView === "history" && openedImport.job?.kind === "import" ? openedImport.job
            : updateActive && updateView === "history" ? openedUpdate.job : null)
        : null
    property string importAccount: ""
    property string upgradeBackup: "[]"
    property alias bottomExpanded: bottom.expanded
    property alias bottomHeight: bottom.requestedHeight
    property alias bottomTab: bottom.selectedTab
    property alias listWidths: workspace.widths
    property bool navigationCollapsed: false
    property real navigationWidth: navigationCollapsed ? 52 : 112
    property int navigationAnimationDuration: 0

    Behavior on navigationWidth {
        NumberAnimation {
            duration: root.navigationAnimationDuration
            easing.type: Easing.InOutCubic
        }
    }
    readonly property bool consentOpen: (setup.confirmation?.visible ?? false) || cancelSheet.visible || reviewUndoSheet.visible
        || capturePlaceSheet.visible || correctionLoader.active || correctionMergeLoader.active
        || ((workspace.listItem as ImportHistory)?.confirmationOpen ?? false)
        || ((workspace.contentItem as BrowseDetails)?.confirmationOpen ?? false)
        || ((workspace.listItem as BrowseTimeline)?.confirmationOpen ?? false)
        || ((workspace.listItem as SearchResults)?.confirmationOpen ?? false)
        || ((workspace.contentItem as SearchContent)?.confirmationOpen ?? false)
        || ((workspace.contentItem as TransferConfirmation)?.confirmationOpen ?? false)
        || ((workspace.contentItem as GraphWorkspace)?.confirmationOpen ?? false)
        || pickerOpen
    readonly property bool settingsWindowActive: settings.visible && settings.active
    readonly property bool mainWindowActive: active && !settingsWindowActive
    readonly property bool mainCommandsAvailable: mainWindowActive && !consentOpen && !shuttingDown
    /// The active window that belongs to this one and has no commands of its own.
    readonly property Window toolWindow: statistics.visible && statistics.active ? statistics
        : activityDetails.visible && activityDetails.active ? activityDetails : null
    readonly property alias statisticsWindow: statistics
    readonly property alias activityDetailsWindow: activityDetails
    readonly property bool settingsAvailable: (mainWindowActive || settingsWindowActive || toolWindow) && !consentOpen && !shuttingDown
    readonly property Window commandWindow: settingsWindowActive ? settings : toolWindow ?? root
    property Component destinationList
    property bool foregroundRecovery: true
    property bool shuttingDown: false
    property bool pickerOpen: false
    property Item settingsInvoker
    property int selectedDestination: 0
    readonly property var destinations: [
        {id: "open_search", label: qsTr("Search"), menu: qsTr("Open Search"), icon: "search", description: qsTr("Photo search will be available here.")},
        {id: "open_browse", label: qsTr("Browse"), menu: qsTr("Open Browse"), icon: "browse", description: ""},
        {id: "open_graph", label: qsTr("Traverse"), menu: qsTr("Open Traverse"), icon: "graph", description: ""},
        {id: "open_import", label: qsTr("Import"), menu: qsTr("Open Import"), icon: "import", description: ""},
        {id: "open_update_library", label: qsTr("Update"), menu: qsTr("Open Update"), icon: "update", description: qsTr("Library updates will be available here.")},
        {id: "open_index", label: qsTr("Index"), menu: qsTr("Open Index"), icon: "browse", description: ""},
        {id: "open_analyze", label: qsTr("Analyze"), menu: qsTr("Open Analyze"), icon: "analyze", description: qsTr("Photo and video analysis will be available here.")},
        {id: "open_review", label: qsTr("Review"), menu: qsTr("Open Review"), icon: "review", description: qsTr("Check saved findings against their images and fix them.")},
        {id: "open_status", label: qsTr("Status"), menu: qsTr("Open Status"), icon: "info", description: ""}
    ]
    signal retryRequested()
    signal setupConfirmed()
    signal setupCanceled()

    function graphSource(): var {
        return (workspace.contentItem as BrowseDetails) ?? (workspace.contentItem as SearchContent)
    }

    function canRunGraph(command: string): bool {
        if (!mainCommandsAvailable || browserOpen || !graphAvailable)
            return false
        if (command === "show_in_graph")
            return Boolean(graphSource()?.graphMedia)
        return graphActive && (workspace.contentItem as GraphWorkspace)?.canRun(command) === true
    }

    function runGraph(command: string): void {
        if (!canRunGraph(command))
            return
        if (command === "show_in_graph") {
            const details = graphSource()
            showInGraph(details.graphMedia, details.graphAccount)
        } else {
            (workspace.contentItem as GraphWorkspace)?.run(command)
        }
    }

    function showInGraph(id: string, account: string): void {
        if (graphAvailable && id) {
            browserOpen = false
            graphController.open(id, account)
            selectedDestination = destinations.findIndex(entry => entry.id === "open_graph")
        }
    }

    function revealInBrowse(id: string, account: string): void {
        if (libraryState === "ready" && browseController) {
            browserOpen = false
            selectedDestination = destinations.findIndex(entry => entry.id === "open_browse")
            browsePanes.showingRemoved = false
            browsePanes.showingThemes = false
            browseController.reveal(id, account)
            Qt.callLater(focusBrowse)
        }
    }

    function revealRecord(id: string, account: string, historical: bool): void {
        if (historical)
            historicalShown = true
        revealInBrowse(id, account)
    }

    /// Decisions and reviews change what the other views show.
    function refreshAfterTransfers(source: var): void {
        if (source !== browseController)
            browseController?.refresh?.()
        for (const view of [searchController, similarityController]) {
            if (source !== view)
                view?.poll?.()
        }
        if (source !== themeController)
            themeController?.refresh?.()
        jobController.refreshReports()
    }

    Connections {
        target: root.browseController
        ignoreUnknownSignals: true
        function onTransfersCommitted(): void { root.refreshAfterTransfers(root.browseController) }
        function onReviewResolved(items: string): void { root.reviewSelected(JSON.parse(items)) }
    }
    Connections {
        target: root.searchController
        ignoreUnknownSignals: true
        function onTransfersCommitted(): void { root.refreshAfterTransfers(root.searchController) }
        function onReviewResolved(items: string): void { root.reviewSelected(JSON.parse(items)) }
    }
    Connections {
        target: root.similarityController
        ignoreUnknownSignals: true
        function onTransfersCommitted(): void { root.refreshAfterTransfers(root.similarityController) }
        function onReviewResolved(items: string): void { root.reviewSelected(JSON.parse(items)) }
    }

    Connections {
        target: root.themeController
        ignoreUnknownSignals: true
        function onTransfersCommitted(): void { root.refreshAfterTransfers(root.themeController) }
        function onReviewResolved(items: string): void { root.reviewSelected(JSON.parse(items)) }
    }

    function focusBrowse(): void {
        if (!browseActive || browserOpen || !mainWindowActive || consentOpen)
            return
        if (browsePanes.showingRemoved)
            (workspace.contentItem as RemovedItems)?.focusBack()
        else if (themesActive)
            (workspace.sidePanelItem as ThemeList)?.focusList()
        else
            (workspace.listItem as BrowseTimeline)?.focusTimeline()
    }

    function showSimilar(media: string, account: string): void {
        if (!similarityController || media === "")
            return
        if (searchActive && !similarityActive)
            textSearchScroll = (workspace.listItem as SearchResults)?.scrollPosition() ?? 0
        browserOpen = false
        similarityActive = true
        searchMode = "basic"
        selectedDestination = destinations.findIndex(entry => entry.id === "open_search")
        similarityController.findSimilar(media, account)
    }

    function returnToTextSearch(focusQuery: bool): void {
        chooseSearchMode("basic")
        const wasSimilar = similarityActive
        similarityActive = false
        Qt.callLater(() => {
            if (wasSimilar)
                (workspace.listItem as SearchResults)?.restoreScroll(textSearchScroll)
            if (focusQuery)
                focusSearch()
        })
    }

    function searchForTheme(text: string, account: string): void {
        if (!findAvailable)
            return
        browserOpen = false
        selectedDestination = destinations.findIndex(entry => entry.id === "open_search")
        returnToTextSearch(false)
        searchDraft = text
        searchController.searchFor(text, account)
    }

    function chooseSearchMode(mode: string): void {
        if (mode === searchMode)
            return
        if (mode === "ask") {
            basicSearchScroll = (workspace.listItem as SearchResults)?.scrollPosition() ?? 0
            searchMode = "ask"
            Qt.callLater(() => (workspace.contentItem as AskChat)?.focusComposer())
        } else {
            searchMode = "basic"
            Qt.callLater(() => (workspace.listItem as SearchResults)?.restoreScroll(basicSearchScroll))
        }
    }

    function askAboutItem(media: var): void {
        if (!askController || !media?.id)
            return
        askReference = media
        chooseSearchMode("ask")
    }

    function focusSearch(): void {
        if (searchActive && findAvailable && !browserOpen)
            (workspace.contentItem as SearchContent)?.focusQuery()
    }

    /// Every app action with its shortcuts, and the actions each binding runs.
    readonly property var shortcuts: JSON.parse(settingsController?.shortcuts ?? '{"actions":[],"keys":{}}')

    /// The native key filter offers each possible shortcut here before a menu or
    /// control sees it, first as an offer and then as a press. Returns whether
    /// an action owns it now.
    function handleKey(binding: string, press: bool, repeat: bool): bool {
        const actions = shortcuts.keys[binding]
        if (!actions || settings.recordingShortcut)
            return false
        // A held key runs nothing more, even after its action opened a sheet.
        if (repeat)
            return true
        const id = actions.find(id => actionAvailable(id))
        if (id === undefined)
            return false
        if (press)
            runAction(id)
        return true
    }

    /// The binding a menu item shows. The item never receives the key itself.
    function menuShortcut(id: string): string {
        const action = shortcuts.actions.find(entry => entry.id === id)
        return action?.current.find(entry => !entry.problem)?.binding ?? ""
    }

    function actionAvailable(id: string): bool {
        if (id === "open_settings")
            return settingsAvailable
        if (!mainCommandsAvailable)
            return false
        switch (id) {
        case "find_photos": return findAvailable
        case "ask_a_question": return findAvailable && askController !== null
        case "open_google_photos": return openBrowserAvailable
        case "close_google_photos": return browserOpen
        case "show_historical_records": return historicalAvailable
        case "show_activity":
        case "show_jobs":
        case "show_problems": return true
        case "collapse_bottom_pane": return bottom.expanded
        // An action of the browser may share this shortcut.
        case "new_import": return importActive && jobsAvailable && !browserOpen
        case "stop_job": return selectedJob?.actions.stop ?? false
        // Update sessions resume from their saved item in the browser, not the queue.
        case "resume_job": return (selectedJob?.actions.resume ?? false) && selectedJob.kind !== "update"
            && selectedJob.id !== undoingReview
        case "cancel_job": return selectedJob?.actions.cancel ?? false
        }
        if (id === "show_in_graph" || id === "show_in_browse" || id.startsWith("graph_"))
            return canRunGraph(id)
        if (destinations.some(entry => entry.id === id))
            return id !== "open_graph" || graphAvailable
        return actionButton(id) !== null
    }

    /// Run an action from a menu or shortcut, on the target the view has selected.
    function runAction(id: string): void {
        if (!actionAvailable(id))
            return
        switch (id) {
        case "new_import":
            runJob(id, null)
            break
        case "stop_job":
        case "resume_job":
        case "cancel_job":
            runJob(id, selectedJob)
            break
        case "open_settings":
        case "find_photos":
        case "ask_a_question":
        case "open_google_photos":
        case "close_google_photos":
        case "show_historical_records":
        case "show_activity":
        case "show_jobs":
        case "show_problems":
        case "collapse_bottom_pane":
            run(id, null)
            break
        default:
            if (id === "show_in_graph" || id === "show_in_browse" || id.startsWith("graph_"))
                runGraph(id)
            else if (destinations.some(entry => entry.id === id))
                run(id, null)
            else
                actionButton(id).click()
        }
    }

    function holds(ancestor: Item, item: Item): bool {
        for (let at = item; at; at = at.parent) {
            if (at === ancestor)
                return true
        }
        return false
    }

    /// The button on screen that runs an action, or null. The button already has
    /// the target, availability and confirmation. When several qualify, the one
    /// nearest the focus counts, and a tie counts as none.
    function actionButton(id: string): var {
        // An open sheet or menu covers the buttons behind it.
        if (holds(root.Overlay.overlay, activeFocusItem))
            return null
        const found = []
        const visit = item => {
            if (!item.visible || !item.enabled)
                return
            if (item.actionId === id && (!item.actionRow || (item.actionRow as ActionRow)?.current || holds(item.actionRow, activeFocusItem)))
                found.push(item)
            for (const child of item.children)
                visit(child)
        }
        visit(contentItem)
        for (let scope = activeFocusItem; scope && found.length > 1; scope = scope.parent) {
            const near = found.filter(button => holds(scope, button))
            if (near.length > 0)
                return near.length === 1 ? near[0] : null
        }
        return found.length === 1 ? found[0] : null
    }

    function run(command: string, source: Item): void {
        if (command === "open_settings" && settingsAvailable) {
            if (mainWindowActive)
                settingsInvoker = source ?? activeFocusItem
            settings.open()
        } else if (mainCommandsAvailable) {
            const destination = destinations.findIndex(entry => entry.id === command)
            const tab = bottom.tabs.findIndex(entry => entry.show === command)
            if (command === "find_photos" && findAvailable) {
                browserOpen = false
                if (command !== "open_update_library") {
                    updateTarget = ""
                    updateTargetAddress = ""
                }
                selectedDestination = destinations.findIndex(entry => entry.id === "open_search")
                returnToTextSearch(true)
            } else if (command === "ask_a_question" && findAvailable && askController) {
                browserOpen = false
                selectedDestination = destinations.findIndex(entry => entry.id === "open_search")
                chooseSearchMode("ask")
                Qt.callLater(() => (workspace.contentItem as AskChat)?.focusComposer())
            } else if (command === "open_google_photos") {
                openBrowser()
            } else if (command === "close_google_photos") {
                closeBrowser()
            } else if (destination >= 0 && (command !== "open_graph" || graphAvailable)) {
                browserOpen = false
                selectedDestination = destination
                if (indexActive)
                    indexTarget = ""
                if (analysisActive)
                    analysisTarget = ""
                if (indexActive)
                    showIndex(indexJobId)
                else if (analysisActive)
                    chooseAnalysisView(analysisView)
                else if (reviewActive)
                    chooseReviewView(reviewView)
                else if (updateActive)
                    Qt.callLater(focusUpdate)
                else if (importActive && showingAnalysisJob)
                    restoreImportSelection()
                if (browseActive) {
                    browsePanes.refreshRemovedItems()
                    // Another destination may have opened its own job.
                    if (themesActive && browsePanes.organizing)
                        showConcepts(conceptsJobId)
                    else
                        Qt.callLater(focusBrowse)
                }
            } else if (tab >= 0) {
                bottom.expand(tab)
                if (!source)
                    bottom.focusTab()
            } else if (command === "show_historical_records" && historicalAvailable) {
                historicalShown = !historicalShown
            } else if (command === "collapse_bottom_pane" && bottom.expanded)
                bottom.collapse()
        }
    }

    function openBrowser(): void {
        if (!openBrowserAvailable)
            return
        browserInvoker = activeFocusItem
        browserLoaded = true
        browserOpen = true
        browser.focusPage()
    }

    function closeBrowser(): void {
        if (!browserOpen)
            return
        browserOpen = false
        if (browser)
            browser.openItemMessage = ""
        if (browserInvoker?.visible && browserInvoker.enabled)
            browserInvoker.forceActiveFocus()
        else
            sidebar.focusSelection()
        browserInvoker = null
    }

    /// Act on one job. The queue checks the command again when it arrives.
    function correctDetails(media: string, claim: string, source: Item): void {
        if (!correctionsAvailable || !media)
            return
        correctionInvoker = source
        correctionClaim = claim
        browseController.openCorrection(media)
        correctionMedia = media
    }

    function closeCorrection(): void {
        correctionMedia = ""
        correctionJob = ""
        correctionClaim = ""
        browseController?.dismissCorrection?.()
        if (correctionInvoker?.visible && correctionInvoker?.enabled)
            correctionInvoker.forceActiveFocus()
        correctionInvoker = null
    }

    Loader {
        id: correctionLoader
        active: root.correctionMedia !== ""
        onLoaded: (item as CorrectionSheet).open()
        sourceComponent: CorrectionSheet {
            response: root.correctionResult
            focusedClaim: root.correctionClaim
            onSaveRequested: changes => root.browseController.saveCorrection(JSON.stringify(changes))
            onReloadRequested: root.browseController.openCorrection(root.correctionMedia)
            onAccepted: {
                root.activeSearchController?.refresh?.()
                root.themeController?.refresh?.()
                if (root.graphActive && root.graphAvailable)
                    root.graphController.enter(root.browseView.revision ?? "")
            }
            onClosed: root.closeCorrection()
        }
    }

    Loader {
        id: correctionMergeLoader
        active: root.correctionJob !== ""
        onLoaded: (item as CorrectionMergeSheet).open()
        sourceComponent: CorrectionMergeSheet {
            response: root.correctionResult
            onReloadRequested: root.browseController.openCorrectionMerge(root.correctionJob)
            onResolveRequested: choices => root.browseController.resolveCorrectionMerge(JSON.stringify(choices))
            onClosed: root.closeCorrection()
        }
    }

    function runJob(command: string, job: var): void {
        if (command === "resolve_correction_merge" && correctionsAvailable && job?.id) {
            correctionInvoker = activeFocusItem
            browseController.openCorrectionMerge(job.id)
            correctionJob = job.id
            return
        }
        if (!mainCommandsAvailable)
            return
        if (command === "view_progress" && job?.kind === "remove") {
            // A removal has no progress page: show the library it changes.
            browserOpen = false
            run("open_browse", null)
        } else if (command === "new_index" || command === "view_progress" && job?.kind === "index") {
            browserOpen = false
            indexTarget = ""
            showIndex(command === "new_index" ? "" : job.id)
        } else if (command === "new_analysis" || command === "view_progress" && job?.kind === "analyze") {
            browserOpen = false
            analysisTarget = ""
            showAnalysis(command === "new_analysis" ? "" : job.id)
        } else if (command === "view_progress" && job?.kind === "concepts") {
            browserOpen = false
            showConcepts(job.id)
        } else if (command === "new_review" || command === "view_progress" && job?.kind === "review") {
            browserOpen = false
            showReview(command === "new_review" ? "" : job.id)
        } else if (command === "view_progress" && job?.kind === "update") {
            browserOpen = false
            updateTarget = ""
            updateTargetAddress = ""
            showUpdate(job.id)
        } else if (command === "view_progress" && job || command === "new_import") {
            browserOpen = false
            showImport(command === "new_import" ? "" : job.id)
        } else if (!jobsAvailable || !job)
            return
        else if (command === "stop_job")
            jobController.stop(job.id, job.generation)
        else if (command === "resume_job")
            jobController.resume(job.id, job.generation)
        else if (command === "continue_without_capture_places")
            capturePlaceSheet.ask(job)
        else if (command === "cancel_job")
            cancelSheet.ask(job)
        else if (command === "open_update_item" && job.kind === "update" && job.state === "stopped"
                 && job.updateTarget && openBrowserAvailable) {
            openBrowser()
            const target = job.updateTarget
            if (browser) {
                browser.resumeSession = job.id
                browser.openSavedItem(target.account, job.account, target.saved ?? target.start)
            }
        }
        else if (command === "confirm_moves_and_copies" && job.state === "done") {
            transferJob = job.id
            Qt.callLater(() => (workspace.contentItem as TransferConfirmation)?.focusFirst())
        }
        else if (command === "set_limit")
            jobController.setLimit(job.id, job.generation, job.limit)
        else if (command === "replace_export")
            Qt.callLater(replaceImportExport, job.id, job.generation)
    }

    function importMessage(): string {
        switch (queue.state) {
        case "ready":
            return qsTr("Opening the import…")
        case "checking":
            return qsTr("Opening the job queue…")
        case "in_use":
            return qsTr("Another copy of the app is running this library’s jobs. Quit it, then select Recheck.")
        case "storage":
            return qsTr("The app could not open its private library files. Check disk space and folder access, then select Recheck.")
        default:
            return qsTr("The job queue is unavailable. Check the Neo4j service, then select Recheck.")
        }
    }

    // The native panel runs a nested event loop. Enter it from the window
    // after the requesting pane's signal has returned.
    function chooseFile(backup: bool): string {
        if (pickerOpen || shuttingDown)
            return "[]"
        const prompt = backup ? qsTr("Choose the dump that neo4j-admin made of this library.")
            : qsTr("Choose the extracted Takeout folder, or every ZIP or TGZ part of one export.")
        pickerOpen = true
        try {
            return openPanel.choose(backup, prompt, qsTr("Choose"))
        } finally {
            pickerOpen = false
        }
    }

    function chooseFolder(): string {
        if (pickerOpen || shuttingDown)
            return "[]"
        pickerOpen = true
        try {
            return openPanel.chooseFolder(qsTr("Choose the Codex profile folder."), qsTr("Choose"))
        } finally {
            pickerOpen = false
        }
    }

    function chooseImportExport(): void {
        if (importActive && importView === "photos" && jobsAvailable
                && (importSelection.pendingLimit ?? null) === null)
            jobController.chooseExport(chooseFile(false))
    }

    function replaceImportExport(id: string, generation: var): void {
        if (jobsAvailable)
            jobController.replaceExport(id, generation, chooseFile(false))
    }

    function chooseBackup(): void {
        if (!importActive || !importUpgrade)
            return
        const chosen = chooseFile(true)
        if (chosen !== "[]")
            upgradeBackup = chosen
    }

    function openStatusTask(task: string, account: var): void {
        if (!jobsAvailable || !account || coverageView.actionable !== true)
            return
        account = coverageView.snapshot?.accounts.find(row => row.id === account.id)
        if (!account)
            return
        if ((task === "analyze" && !(account.counts.analysis_eligible > 0))
                || (task === "index" && !(account.counts.index_eligible > 0)))
            return
        if (task === "import") {
            if (importSelection.pendingLimit == null)
                importAccount = account.address
            showImport("")
            if (importSelection.pendingLimit == null && (workspace.contentItem as ImportSetup) !== null)
                workspace.contentItem.account = account.address
        } else if (task === "analyze") {
            analyzeWaiting(account.id)
        } else if (task === "index") {
            indexTarget = indexSetup.pending?.account ?? account.id
            showIndex("")
            const setup = workspace.contentItem as IndexSetup
            if (setup && !indexSetup.pending)
                setup.account = indexTarget
        } else if (task === "update") {
            updateTarget = account.id
            updateTargetAddress = account.address
            selectedDestination = destinations.findIndex(entry => entry.id === "open_update_library")
            chooseUpdateView("new")
        }
    }

    function showImport(jobId: string): void {
        selectedDestination = destinations.findIndex(entry => entry.id === "open_import")
        importView = jobId === "" ? "photos" : "history"
        if (jobId !== "")
            importJobId = jobId
        restoreImportSelection()
        Qt.callLater(focusImport)
    }

    function restoreImportSelection(): void {
        const needsOpen = showingAnalysisJob || openedImport.id !== importJobId
        showingAnalysisJob = false
        if (needsOpen)
            jobController.open(importJobId)
    }

    function showIndex(jobId: string): void {
        selectedDestination = destinations.findIndex(entry => entry.id === "open_index")
        indexJobId = jobId
        showingAnalysisJob = true
        jobController.open(jobId)
        if (jobId === "" && jobsAvailable)
            jobController.estimateIndex(indexTarget || indexSetup?.account || "")
        Qt.callLater(focusIndex)
    }

    function focusIndex(): void {
        if (!indexActive || browserOpen || !mainWindowActive || consentOpen)
            return
        if (indexJobId !== "")
            (workspace.listItem as ImportHistory)?.focusSelection()
        else
            (workspace.contentItem as IndexSetup)?.focusFirst()
    }

    /// Open Analyze setup for the waiting items of one account, or of all.
    function analyzeWaiting(account: string): void {
        if (!mainCommandsAvailable || !jobsAvailable)
            return
        browserOpen = false
        analysisTarget = analysisSetup.pending?.account ?? account
        showAnalysis("")
        const setup = workspace.contentItem as AnalyzeSetup
        if (setup && !analysisSetup.pending)
            setup.selectWaiting(analysisTarget)
    }

    function showAnalysis(jobId: string): void {
        selectedDestination = destinations.findIndex(entry => entry.id === "open_analyze")
        if (jobId !== "")
            analysisJobId = jobId
        chooseAnalysisView(jobId === "" ? "new" : "history")
    }

    function chooseAnalysisView(view: string): void {
        analysisView = view
        showingAnalysisJob = true
        jobController.open(view === "history" ? analysisJobId : "")
        if (view === "new" && jobsAvailable)
            jobController.estimateAnalysis(analysisTarget)
        Qt.callLater(focusAnalysis)
    }

    function focusAnalysis(): void {
        if (!analysisActive || browserOpen || !mainWindowActive || consentOpen)
            return
        if (analysisView === "history")
            (workspace.listItem as ImportHistory)?.focusSelection()
        else
            (workspace.contentItem as AnalyzeSetup)?.focusFirst()
    }

    /// Organize labels: a new run, or an earlier one.
    function showConcepts(jobId: string): void {
        selectedDestination = destinations.findIndex(entry => entry.id === "open_browse")
        if (!browsePanes.showingThemes)
            browsePanes.chooseView("themes")
        browsePanes.organizing = true
        conceptsJobId = jobId
        showingAnalysisJob = true
        jobController.open(jobId)
        if (jobId === "" && jobsAvailable)
            jobController.estimateConcepts()
        Qt.callLater(() => (workspace.contentItem as ConceptsSetup)?.focusFirst())
    }

    function showReview(jobId: string): void {
        selectedDestination = destinations.findIndex(entry => entry.id === "open_review")
        if (jobId !== "")
            reviewJobId = jobId
        chooseReviewView(jobId === "" ? "new" : "history")
    }

    function chooseReviewView(view: string): void {
        reviewView = view
        showingAnalysisJob = true
        jobController.open(view === "history" ? reviewJobId : "")
        if (view === "history" && reviewJobId !== "")
            jobController.openReviewChanges(reviewJobId, reviewChanges.job === reviewJobId ? reviewChanges.kind : "")
        else if (view === "new")
            estimateReview()
        Qt.callLater(focusReview)
    }

    /// Start a review of exact items.
    function reviewSelected(items: var): void {
        if (!mainCommandsAvailable || !jobsAvailable)
            return
        browserOpen = false
        reviewItems = items
        showReview("")
    }

    function estimateReview(): void {
        if (reviewActive && reviewView === "new" && jobsAvailable)
            (workspace.contentItem as ReviewSetup)?.requestEstimate()
    }

    function showReviewChange(change: string): void {
        if (!mainCommandsAvailable || !jobsAvailable)
            return
        requestedChange = change
        jobController.showReviewChange(change)
    }

    // The change names its review.
    onReviewChangesChanged: {
        if (requestedChange !== "" && reviewChanges.shownId === requestedChange && reviewChanges.shown)
            Qt.callLater(openRequestedChange)
    }

    function openRequestedChange(): void {
        if (requestedChange === "")
            return
        requestedChange = ""
        browserOpen = false
        selectedDestination = destinations.findIndex(entry => entry.id === "open_review")
        // A change that is gone has no review to open.
        reviewJobId = reviewChanges.shown?.job ?? ""
        chooseReviewView("history")
    }

    /// The review whose changes are being undone. It cannot resume meanwhile.
    readonly property string undoingReview: reviewUndoState === "running" ? reviewChanges.undo.job : ""
    readonly property string reviewUndoState: reviewChanges.undo?.state ?? ""
    onReviewUndoStateChanged: if (reviewUndoState === "done") refreshAfterTransfers(null)

    function focusReview(): void {
        if (!reviewActive || browserOpen || !mainWindowActive || consentOpen)
            return
        if (reviewView === "history")
            (workspace.listItem as ImportHistory)?.focusSelection()
        else
            (workspace.contentItem as ReviewSetup)?.focusFirst()
    }

    function showUpdate(jobId: string): void {
        selectedDestination = destinations.findIndex(entry => entry.id === "open_update_library")
        jobController.openUpdate(jobId)
        chooseUpdateView("history")
    }

    function chooseUpdateView(view: string): void {
        updateView = view
        Qt.callLater(focusUpdate)
    }

    function focusUpdate(): void {
        if (!updateActive || browserOpen || !mainWindowActive || consentOpen)
            return
        if (updateView === "history")
            (workspace.listItem as ImportHistory)?.focusSelection()
        else if (openBrowserAvailable)
            (workspace.contentItem as UpdateSetup)?.focusFirst()
    }

    function focusImport(): void {
        if (!importActive || browserOpen || !mainWindowActive || consentOpen)
            return
        if (importView === "history")
            (workspace.listItem as ImportHistory)?.focusSelection()
        else
            (workspace.contentItem as ImportSetup)?.focusFirst()
    }

    function focusSelectedJob(): void {
        if (mainWindowActive && !shuttingDown && (!activeFocusItem || activeFocusItem === contentItem))
            sidebar.focusSelection()
    }

    Connections {
        target: root.browseController

        function onRemovalCommitted(restoreFocus: bool): void {
            root.jobController.refreshReports()
            if (root.browseActive) {
                browsePanes.refreshRemovedItems()
                if (restoreFocus && !browsePanes.showingRemoved)
                    Qt.callLater(root.focusBrowse)
            }
        }
    }

    onJobsAvailableChanged: {
        if (indexActive && jobsAvailable && indexJobId === "")
            jobController.estimateIndex((workspace.contentItem as IndexSetup)?.account ?? indexTarget ?? "")
        if (analysisActive && jobsAvailable && analysisView === "new")
            jobController.estimateAnalysis("")
        if (themesActive && browsePanes.organizing && jobsAvailable)
            jobController.estimateConcepts()
        if (jobsAvailable) {
            estimateReview()
            if (reviewActive && reviewView === "history" && reviewJobId !== "")
                jobController.openReviewChanges(reviewJobId, "")
        }
    }

    Connections {
        target: root.jobController

        function onJobChanged(job: string): void {
            const saved = JSON.parse(job)
            bottom.recordJob(saved)
            if (root.analysisActive && root.analysisView === "new" && saved.state === "done")
                root.jobController.estimateAnalysis((workspace.contentItem as AnalyzeSetup)?.account ?? "")
            if (["done", "stopped", "canceled", "failed"].includes(saved.state)) {
                root.estimateReview()
                if (saved.kind === "review" && (saved.analysisProgress?.triples ?? 0) > 0)
                    root.refreshAfterTransfers(null)
            }
            if (saved.kind === "remove" && ["done", "stopped", "canceled", "failed"].includes(saved.state)
                    && (saved.analysisProgress?.succeeded ?? 0) > 0) {
                root.browseController?.refresh()
                root.searchController?.poll()
                root.similarityController?.poll()
                root.themeController?.refresh()
                root.jobController.refreshReports()
                if (root.browseActive)
                    browsePanes.refreshRemovedItems()
            } else if (root.browseActive && (saved.calls?.described ?? 0) > 0) {
                root.browseController?.refresh()
            }
        }
        function onStarted(id: string): void {
            root.importAccount = ""
            root.importLimitDraft = null
            root.importReimportDraft = true
            root.importFollowUpDraft = null
            if (root.importActive)
                root.showImport(id)
        }
        function onImportHistoryDeleted(id: string): void {
            if (root.importJobId === id)
                root.importJobId = ""
        }
        function onStartedIndex(id: string): void {
            if (root.indexActive)
                root.showIndex(id)
        }
        function onStartedAnalysis(id: string): void {
            if (root.analysisActive)
                root.showAnalysis(id)
        }
        function onStartedConcepts(id: string): void {
            if (root.themesActive && browsePanes.organizing)
                root.showConcepts(id)
        }
        function onStartedReview(id: string): void {
            root.reviewItems = null
            if (root.reviewActive)
                root.showReview(id)
        }
        function onStartedUpdate(id: string): void {
            if (root.browserOpen || root.updateActive) {
                root.jobController.openUpdate(id)
                root.chooseUpdateView("history")
            }
            if (root.browserOpen && root.browser)
                root.browser.resumeSession = id
        }
        function onRefused(code: string): void {
            bottom.refused(code)
        }
    }

    JobCancelSheet {
        id: cancelSheet
        job: root.activeJobs.jobs.find(job => job.id === jobId) ?? null
        onCancelConfirmed: job => root.jobController.cancel(job.id, job.generation)
        onClosed: Qt.callLater(root.focusSelectedJob)
    }

    ReviewUndoSheet {
        id: reviewUndoSheet
        onUndoConfirmed: job => root.jobController.undoReview(job, "")
        onClosed: Qt.callLater(root.focusReview)
    }

    CapturePlaceSheet {
        id: capturePlaceSheet
        currentJob: root.openedImport.job
        onSkipConfirmed: job => root.jobController.continueWithoutCapturePlaces(job.id, job.generation)
        onClosed: Qt.callLater(root.focusSelectedJob)
    }

    Component {
        id: browserPane

        GooglePhotosBrowser {
            objectName: "googlePhotosBrowser"
            controller: root.viewerController
            startUrl: root.browserStartUrl
            updateSession: root.openedUpdate.job
            slideshow: root.slideshow
            calls: root.importSelection
            upgradeRequired: root.importUpgrade
            separatorColor: root.separatorColor
            targetAccount: root.updateTarget
            targetAddress: root.updateTargetAddress
            onCloseRequested: root.run("close_google_photos", null)
            onProgressRequested: session => root.runJob("view_progress", session)
            onAnalyzeRequested: root.runJob("new_analysis", null)
        }
    }

    Component {
        id: searchViewBarPane
        WorkspaceViewBar {
            objectName: "searchViewBar"
            selectedView: root.searchMode
            views: [
                {id: "basic", name: "basicSearchMode", label: qsTr("Basic Search"), icon: "icons/search.png"},
                {id: "ask", name: "askMode", label: qsTr("Ask"), icon: "icons/ask.png"}
            ]
            enabledViews: !root.importUpgrade
            onChosen: mode => root.chooseSearchMode(mode)
        }
    }

    Component {
        id: askPane
        AskChat {
            controller: root.askController
            draft: root.askDraft
            account: root.askAccount
            reference: root.askReference
            savedScroll: root.askScroll
            disclosureState: root.askDisclosures
            onDraftEdited: value => root.askDraft = value
            onAccountEdited: value => root.askAccount = value
            onReferenceRemoved: root.askReference = null
            onScrollSaved: value => root.askScroll = value
            onDisclosureEdited: states => root.askDisclosures = states
            onSettingsRequested: {
                settings.selectedCategory = "taskSettings"
                root.run("open_settings", null)
            }
        }
    }

    Component {
        id: searchResultsPane
        SearchResults {
            controller: root.activeSearchController
            view: root.searchView
        }
    }

    Component {
        id: searchContentPane
        SearchContent {
            controller: root.activeSearchController
            view: root.searchView
            draft: root.searchDraft
            upgradeRequired: root.importUpgrade
            canRemove: root.jobsAvailable && !root.importUpgrade
            onDraftEdited: value => root.searchDraft = value
            similarityAvailable: root.similarityController !== null
            askAvailable: root.askController !== null && !root.importUpgrade
            onAskRequested: media => root.askAboutItem(media)
            onFindSimilar: (media, account) => root.showSimilar(media, account)
            onBackToSearch: root.returnToTextSearch(true)
            onGoToIndex: root.run("open_index", null)
            graphAvailable: root.graphAvailable
            onShowInGraph: (id, account) => root.showInGraph(id, account)
            correctionsAvailable: root.correctionsAvailable
            reviewAvailable: root.jobsAvailable
            onReviewRequested: media => root.reviewSelected([media])
            onChangeRequested: change => root.showReviewChange(change)
            onCorrectRequested: (media, source) => root.correctDetails(media, "", source)
            onRevealRequested: (media, account, historical) => root.revealRecord(media, account, historical)
        }
    }

    Component {
        id: graphPane
        GraphWorkspace {
            controller: root.graphController
            forceLayout: root.graphForceLayout
            filterSettings: root.graphFilters
            inspectorWidth: root.graphInspectorWidth
            onLayoutRequested: force => root.graphForceLayout = force
            onFiltersRequested: json => root.graphFilters = json
            onInspectorResized: width => root.graphInspectorWidth = width
            onBrowseRequested: (media, account) => root.revealInBrowse(media, account)
            correctionsAvailable: root.correctionsAvailable
            reviewAvailable: root.jobsAvailable
            onChangeRequested: change => root.showReviewChange(change)
            onCorrectRequested: (media, claim, source) => root.correctDetails(media, claim, source)
            onGoToBrowse: root.run("open_browse", null)
            onGoToAnalyze: root.runJob("new_analysis", null)
            onGoToIndex: root.run("open_index", null)
            onGoToImport: root.run("open_import", null)
        }
    }

    Component {
        id: transferPane
        TransferConfirmation {
            controller: root.browseController
            jobId: root.transferJob
            place: root.transferPlace
            unavailable: root.importUpgrade ? qsTr("Upgrade the local library in Import to record decisions.")
                : root.jobsAvailable ? "" : root.importMessage()
            onPlaceSaved: place => root.transferPlace = place
            onBackRequested: {
                root.transferJob = ""
                Qt.callLater(root.updateActive ? root.focusUpdate : root.focusImport)
            }
        }
    }

    BrowsePanes {
        id: browsePanes
        controller: root.browseController
        view: root.browseView
        themeController: root.themeController
        themeView: root.themeView
        onThemeLayoutRequested: flat => root.themesFlat = flat
        conceptsSetup: JSON.parse(root.jobController.conceptsSetup ?? "{}")
        conceptsHistory: JSON.parse(root.jobController.conceptsHistory ?? "{}")
        conceptsJob: root.openedImport.job?.kind === "concepts" ? root.openedImport.job : null
        conceptsIssues: root.importIssues.failed
        conceptsTask: JSON.parse(root.settingsController?.view ?? "{}").tasks?.find(task => task.id === "place_concepts") ?? null
        defaultLimit: root.importSelection.callLimit
        onOrganizeRequested: root.showConcepts("")
        onConceptsJobRequested: id => root.showConcepts(id)
        onConceptsEstimateRequested: root.jobController.estimateConcepts()
        onConceptsStartRequested: (all, limit) => root.jobController.startConcepts(all, limit)
        onMoreConceptsHistoryRequested: root.jobController.moreConceptsHistory()
        onJobCommandRequested: (command, job) => root.runJob(command, job)
        canRemove: root.jobsAvailable && !root.importUpgrade
        onAnalyzeRequested: account => root.analyzeWaiting(account)
        onSearchRequested: (text, account) => root.searchForTheme(text, account)
        similarityAvailable: root.similarityController !== null
        onFindSimilar: (media, account) => root.showSimilar(media, account)
        onTimelineRequested: Qt.callLater(root.focusBrowse)
        upgradeRequired: root.importUpgrade
        graphAvailable: root.graphAvailable
        onShowInGraph: (id, account) => root.showInGraph(id, account)
        correctionsAvailable: root.correctionsAvailable
        reviewAvailable: root.jobsAvailable
        onReviewRequested: media => root.reviewSelected([media])
        onChangeRequested: change => root.showReviewChange(change)
        onCorrectRequested: (media, source) => root.correctDetails(media, "", source)
        onRevealRequested: (media, account, historical) => root.revealRecord(media, account, historical)
    }

    ImportPanes {
        id: importPanes
        controller: root.jobController
        history: root.importHistory
        activeJobs: root.activeJobs
        opened: root.openedImport
        selection: root.importSelection
        issues: root.importIssues
        duplicates: root.importDuplicates
        geoapify: root.geoapify
        available: root.jobsAvailable
        view: root.importView
        limitDraft: root.importLimitDraft
        reimportDraft: root.importReimportDraft
        followUpDraft: root.importFollowUpDraft
        account: root.importAccount
        mutedText: root.mutedText
        onCommandRequested: (command, job) => root.runJob(command, job)
        onViewChosen: view => {
            root.importView = view
            Qt.callLater(root.focusImport)
        }
        onExportRequested: Qt.callLater(root.chooseImportExport)
        onDraftLimitEdited: value => root.importLimitDraft = value
        onDraftReimportEdited: value => root.importReimportDraft = value
        onDraftFollowUpEdited: draft => root.importFollowUpDraft = draft
        onAccountEdited: account => root.importAccount = account
        onStatisticsRequested: statistics.open()
        onDetailsRequested: item => activityDetails.open(item)
    }

    IndexPanes {
        id: indexPanes
        targetAccount: root.indexTarget
        controller: root.jobController
        history: root.indexHistory
        activeJobs: root.activeJobs
        jobId: root.indexJobId
        setup: root.indexSetup
        job: root.openedImport.job
        available: root.jobsAvailable
        onCommandRequested: (command, job) => root.runJob(command, job)
        onFocusRequested: root.focusIndex()
    }

    AnalyzePanes {
        id: analyzePanes
        targetAccount: root.analysisTarget
        controller: root.jobController
        view: root.analysisView
        onViewChosen: view => root.chooseAnalysisView(view)
        history: root.analysisHistory
        activeJobs: root.activeJobs
        jobId: root.analysisJobId
        setup: root.analysisSetup
        job: root.openedImport.job
        issues: root.importIssues.failed
        defaultLimit: root.importSelection.callLimit ?? 10000
        available: root.jobsAvailable
        onCommandRequested: (command, job) => root.runJob(command, job)
        onImportRequested: root.showImport("")
        onFocusRequested: root.focusAnalysis()
    }

    ReviewPanes {
        id: reviewPanes
        controller: root.jobController
        view: root.reviewView
        onViewChosen: view => root.chooseReviewView(view)
        history: root.reviewHistory
        activeJobs: root.activeJobs
        jobId: root.reviewJobId
        setup: root.reviewSetup
        changes: root.reviewChanges
        items: root.reviewItems
        job: root.openedImport.job
        issues: root.importIssues.failed
        defaultLimit: root.importSelection.callLimit ?? 10000
        available: root.jobsAvailable
        onCommandRequested: (command, job) => root.runJob(command, job)
        onAnalyzeRequested: root.runJob("new_analysis", null)
        onImportRequested: root.showImport("")
        onFilterRequested: root.reviewItems = null
        onFocusRequested: root.focusReview()
        onUndoAllRequested: job => reviewUndoSheet.ask(job)
        onBrowseRequested: media => root.revealInBrowse(media, "")
    }

    UpdatePanes {
        id: updatePanes
        targetAccount: root.updateTarget
        targetAddress: root.updateTargetAddress
        controller: root.jobController
        view: root.updateView
        onViewChosen: view => root.chooseUpdateView(view)
        browseController: root.browseController
        viewerController: root.viewerController
        history: root.updateHistory
        activeJobs: root.activeJobs
        opened: root.openedUpdate
        slideshow: root.slideshow
        geoapify: root.geoapify
        defaultLimit: root.importSelection.callLimit ?? 10000
        available: root.jobsAvailable
        onCommandRequested: (command, job) => root.runJob(command, job)
        onOpenBrowserRequested: root.openBrowser()
    }

    Component {
        id: statusViewBarPane
        WorkspaceViewBar {
            objectName: "statusViewBar"
            Accessible.name: qsTr("Status views")
            selectedView: root.statusView
            views: [
                {id: "overall", name: "statusOverallView", label: qsTr("Overall"), icon: "icons/import_history.png"},
                {id: "account", name: "statusAccountView", label: qsTr("Per-account"), icon: "icons/general.png"}
            ]
            onChosen: view => root.statusView = view
        }
    }

    Component {
        id: statusContentPane
        StatusDashboard {
            coverage: root.coverageView
            view: root.statusView
            accountId: root.statusAccount
            sortKey: root.statusSort
            descending: root.statusDescending
            jobs: root.activeJobs.jobs ?? []
            actionsAvailable: root.jobsAvailable
            onRefreshRequested: root.browseController?.refreshStatus?.(true)
            onViewRequested: (view, account) => {
                root.statusAccount = account
                root.statusView = view
            }
            onAccountRequested: account => root.statusAccount = account
            onSortRequested: (key, descending) => {
                root.statusSort = key
                root.statusDescending = descending
            }
            onTaskRequested: (task, account) => root.openStatusTask(task, account)
            onProgressRequested: job => {
                const current = root.activeJobs.jobs?.find(entry => entry.id === job.id)
                if (root.jobsAvailable && current)
                    root.runJob("view_progress", current)
            }
        }
    }

    Component {
        id: libraryUpgradePane

        LibraryUpgrade {
            queueState: root.queue.state
            upgradeError: root.queue.upgradeError
            target: root.libraryTarget
            backup: root.upgradeBackup
            onBackupRequested: Qt.callLater(root.chooseBackup)
            onUpgradeRequested: backup => root.jobController.upgrade(backup)
        }
    }

    function requestRetry(): void {
        foregroundRecovery = true
        retryRequested()
    }

    function restoreMainFocus(): void {
        if (shuttingDown || settings.visible)
            return
        requestActivate()
        if (settingsInvoker?.visible && settingsInvoker.enabled)
            settingsInvoker.forceActiveFocus()
        else
            settingsButton.forceActiveFocus()
    }

    function updateRecoveryFocus(): void {
        if (libraryState === "" || libraryState === "checking")
            return
        const foreground = foregroundRecovery
        foregroundRecovery = false
        if (!mainWindowActive || shuttingDown)
            return
        if (foreground && libraryState !== "ready") {
            setup.focusRecovery(true)
        } else if (!activeFocusItem || activeFocusItem === contentItem) {
            sidebar.focusSelection()
        }
    }

    onBrowserOpenChanged: {
        if (!browserOpen)
            Qt.callLater(focusSelectedJob)
    }
    onLibraryStateChanged: {
        if (libraryState !== "ready") { statusAccount = ""; updateTarget = ""; updateTargetAddress = "" }
        // Library setup uses the same area.
        if (libraryState !== "ready")
            browserOpen = false
        Qt.callLater(updateRecoveryFocus)
    }
    Component.onCompleted: Qt.callLater(updateRecoveryFocus)
    onClosing: event => {
        if (pickerOpen) {
            event.accepted = false
            return
        }
        shuttingDown = true
        settings.close()
        statistics.close()
        activityDetails.close()
    }

    ImportStatistics {
        id: statistics
        transientParent: root
        controller: root.jobController
        opened: root.openedImport
    }

    ImportActivityDetails {
        id: activityDetails
        showOriginals: JSON.parse(root.settingsController?.view ?? "{}").showOriginalPhotos ?? true
        transientParent: root
        controller: root.jobController
        opened: root.openedImport
    }

    SettingsWindow {
        id: settings
        transientParent: root
        controller: root.settingsController
        chooseFolder: () => root.chooseFolder()
        onClosing: {
            Qt.callLater(root.restoreMainFocus)
            if (root.analysisActive && root.analysisView === "new" && root.jobsAvailable)
                root.jobController.estimateAnalysis((workspace.contentItem as AnalyzeSetup)?.account ?? "")
            if (root.themesActive && browsePanes.organizing && root.jobsAvailable)
                root.jobController.estimateConcepts()
            root.estimateReview()
        }
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        ToolBar {
            Layout.fillWidth: true
            leftPadding: 24
            rightPadding: 24
            implicitHeight: 64
            background: Rectangle {
                color: root.sidebarSurface

                Rectangle {
                    anchors.bottom: parent.bottom
                    width: parent.width
                    height: 1
                    color: root.separatorColor
                }
            }

            RowLayout {
                anchors.fill: parent
                spacing: 10

                Rectangle {
                    Layout.preferredWidth: 34
                    Layout.preferredHeight: 34
                    radius: 10
                    color: root.selectionColor
                    border.color: root.selectionBorder
                    Accessible.ignored: true

                    Image {
                        anchors.centerIn: parent
                        width: 18
                        height: 18
                        source: "icons/graph.png"
                        sourceSize: Qt.size(48, 48)
                        Accessible.ignored: true
                    }
                }

                Label {
                    Layout.fillWidth: true
                    text: root.title
                    font.bold: true
                }

                ShellButton {
                    objectName: "openGooglePhotosButton"
                    text: qsTr("Open Google Photos")
                    icon.source: "icons/photos.png"
                    enabled: root.openBrowserAvailable
                    onClicked: root.run("open_google_photos", null)
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 0

            Pane {
                id: navigationPane
                objectName: "navigationSidebar"
                Layout.fillHeight: true
                Layout.preferredWidth: root.navigationWidth
                Layout.minimumWidth: root.navigationWidth
                Layout.maximumWidth: root.navigationWidth
                readonly property bool compact: root.navigationCollapsed || width < 108
                clip: true
                topPadding: 12
                bottomPadding: 13
                leftPadding: 6
                rightPadding: 6
                background: Rectangle {
                    color: root.sidebarSurface

                    Rectangle {
                        anchors.right: parent.right
                        width: 1
                        height: parent.height
                        color: root.separatorColor
                    }
                }

                ColumnLayout {
                    anchors.fill: parent
                    spacing: 8

                    BitmapButton {
                        objectName: "toggleNavigationSidebar"
                        Layout.alignment: Qt.AlignRight
                        text: root.navigationCollapsed ? qsTr("Expand navigation sidebar") : qsTr("Collapse navigation sidebar")
                        icon.source: root.navigationCollapsed ? "icons/sidebar_expand.png" : "icons/sidebar_collapse.png"
                        enabled: !root.consentOpen
                        onClicked: {
                            root.navigationAnimationDuration = root.settingsController?.reduceMotion?.() ? 0 : 180
                            root.navigationCollapsed = !root.navigationCollapsed
                        }
                    }

                    Sidebar {
                        id: sidebar
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        entries: root.destinations
                        disabledIds: root.graphAvailable ? [] : ["open_graph"]
                        selectedIndex: root.selectedDestination
                        compact: navigationPane.compact
                        accessibleLabel: qsTr("Navigation")
                        onChosen: index => root.run(root.destinations[index].id, sidebar)
                    }

                    ShellButton {
                        id: settingsButton
                        objectName: "settingsButton"
                        Layout.fillWidth: true
                        text: qsTr("Settings")
                        quiet: true
                        display: navigationPane.compact ? AbstractButton.IconOnly : AbstractButton.TextBesideIcon
                        // Lines up with the destination icons above.
                        leftPadding: 8
                        icon.source: "icons/settings.png"
                        hoverEnabled: true
                        enabled: !root.consentOpen
                        onClicked: root.run("open_settings", settingsButton)

                        ToolTip {
                            parent: settingsButton
                            palette: root.palette
                            readonly property string keys: root.shortcuts.actions.find(entry => entry.id === "open_settings")
                                ?.current.find(entry => !entry.problem)?.text ?? ""
                            text: keys ? qsTr("Open Settings (%1)").arg(keys) : qsTr("Open Settings")
                            delay: 800
                            visible: settingsButton.hovered && root.mainCommandsAvailable
                        }
                    }
                }
            }

            Item {
                Layout.fillWidth: true
                Layout.fillHeight: true

                ColumnLayout {
                    anchors.fill: parent

                    RowLayout {
                        objectName: "historicalRecordsNotice"
                        Layout.fillWidth: true
                        Layout.topMargin: 8
                        Layout.leftMargin: 24
                        Layout.rightMargin: 24
                        visible: root.historicalShown && root.libraryState === "ready"
                            && (root.searchActive || root.browseActive || root.graphActive)
                        spacing: 10

                        Label {
                            Layout.fillWidth: true
                            text: qsTr("Historical records are shown.")
                            wrapMode: Text.WordWrap
                        }
                        ShellButton {
                            objectName: "hideHistoricalRecords"
                            compact: true
                            text: qsTr("Hide")
                            Accessible.name: qsTr("Hide historical records")
                            enabled: root.historicalAvailable
                            onClicked: root.run("show_historical_records", null)
                        }
                    }

                    Workspace {
                        id: workspace
                        objectName: "workspace"
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        visible: root.libraryState === "ready"
                        // Hiding it would unload the list and lose its scroll position.
                        enabled: !root.browserOpen
                        destination: root.destinations[root.selectedDestination].id
                        sideBar: !visible ? null
                            : root.browseActive && root.browseController ? browsePanes.browseViewBarPane
                            : root.importActive ? importPanes.importViewBarPane
                            : root.analysisActive ? analyzePanes.analysisViewBarPane
                            : root.reviewActive ? reviewPanes.reviewViewBarPane
                            : root.updateActive ? updatePanes.updateViewBarPane
                            : root.statusActive ? statusViewBarPane
                            : root.searchActive && root.askController ? searchViewBarPane : null
                        sidePanel: visible && root.themesActive ? browsePanes.themeListPane
                            : visible && root.browseActive && root.browseController
                            && !browsePanes.showingRemoved && root.browseView.order !== "viewer" ? browsePanes.captureDateTreePane : null
                        listContent: !visible ? null
                            : root.askActive ? null
                            : root.searchActive && root.searchController ? searchResultsPane
                            : root.browseActive && root.browseController ? (browsePanes.showingRemoved ? null
                                : root.themesActive ? browsePanes.themeItemsPane : browsePanes.browseListPane)
                            : root.updateActive ? (root.jobsAvailable && root.updateView === "history" ? updatePanes.updateListPane : null)
                            : root.indexActive && root.jobsAvailable ? indexPanes.listPane
                            : root.analysisActive ? (root.jobsAvailable && root.analysisView === "history" ? analyzePanes.analysisListPane : null)
                            : root.reviewActive ? (root.jobsAvailable && root.reviewView === "history" ? reviewPanes.reviewListPane : null)
                            : root.importActive ? (root.jobsAvailable && root.importView === "history" ? importPanes.importListPane : null)
                            : root.graphActive || root.statusActive ? null : root.destinationList
                        destinationContent: root.askActive ? askPane
                            : root.searchActive && root.searchController ? searchContentPane
                            : root.browseActive && root.browseController ? (browsePanes.showingRemoved ? browsePanes.removedItemsPane
                                : root.themesActive ? (browsePanes.organizing ? browsePanes.conceptsPane : browsePanes.themeContentPane) : browsePanes.browseDetailsPane)
                            : root.graphActive && root.graphAvailable ? graphPane
                            : root.statusActive ? statusContentPane
                            : root.reviewingUpdate ? transferPane
                            : root.updateActive && root.jobsAvailable
                                ? (root.updateView === "new" ? updatePanes.updateSetupPane
                                    : root.openedUpdate.job ? updatePanes.updateProgressPane : updatePanes.updateHistoryEmptyPane)
                            : root.indexActive && root.jobsAvailable
                                ? (root.indexJobId === "" ? indexPanes.setupPane
                                    : root.openedImport.job?.kind === "index" ? indexPanes.progressPane : placeholderPane)
                            : root.analysisActive && root.jobsAvailable
                                ? (root.analysisView === "new" ? analyzePanes.analysisSetupPane
                                    : root.openedImport.job?.kind === "analyze" ? analyzePanes.analysisProgressPane
                                    : analyzePanes.analysisHistoryEmptyPane)
                            : root.reviewActive && root.jobsAvailable
                                ? (root.reviewView === "new" ? reviewPanes.reviewSetupPane
                                    : root.openedImport.job?.kind === "review" ? reviewPanes.reviewProgressPane
                                    : reviewPanes.reviewHistoryEmptyPane)
                            : !root.importActive ? placeholderPane
                            : root.importUpgrade ? libraryUpgradePane
                            : root.reviewingImport ? transferPane
                            : !root.jobsAvailable ? placeholderPane
                            : root.importView === "photos" ? importPanes.importSetupPane
                            : root.openedImport.job?.kind === "import" ? importPanes.importProgressPane
                            : root.openedImport.id === "" ? importPanes.importHistoryEmptyPane : placeholderPane

                        Component {
                            id: placeholderPane

                            Item {
                                ColumnLayout {
                                    anchors.top: parent.top
                                    anchors.topMargin: 27
                                    anchors.horizontalCenter: parent.horizontalCenter
                                    width: Math.min(1140, parent.width - 90)
                                    spacing: 20

                                    Label {
                                        text: root.destinations[root.selectedDestination].label
                                        font.pixelSize: 30
                                        font.bold: true
                                        Accessible.role: Accessible.Heading
                                    }

                                    Pane {
                                        Layout.fillWidth: true
                                        padding: 24
                                        background: Rectangle {
                                            radius: 10
                                            color: root.sidebarSurface
                                            border.color: root.separatorColor
                                        }

                                        Label {
                                            width: parent.width
                                            text: root.importActive ? root.importMessage() : root.destinations[root.selectedDestination].description
                                            color: root.mutedText
                                            wrapMode: Text.WordWrap
                                        }
                                    }
                                }
                            }
                        }
                    }

                    LibrarySetup {
                        id: setup
                        objectName: "librarySetup"
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        visible: root.libraryState !== "ready"
                        libraryState: root.libraryState
                        target: root.libraryTarget
                        automaticFocus: false
                        onRetryRequested: root.requestRetry()
                        onSetupConfirmed: {
                            root.foregroundRecovery = true
                            root.setupConfirmed()
                        }
                        onSetupCanceled: {
                            root.foregroundRecovery = true
                            root.setupCanceled()
                        }
                    }
                }

                Loader {
                    id: browserLoader
                    anchors.fill: parent
                    active: root.browserLoaded && !root.shuttingDown
                    visible: root.browserOpen
                    // A hidden item keeps keyboard focus unless it is also disabled.
                    enabled: root.browserOpen
                    sourceComponent: browserPane
                }
            }
        }

        BottomPane {
            id: bottom
            Layout.fillWidth: true
            Layout.preferredHeight: implicitHeight
            maximumHeight: root.height - 410
            libraryState: root.libraryState
            stateMessage: state => setup.message(state)
            jobs: root.activeJobs.jobs
            problems: root.activeJobs.problems
            geoapify: root.geoapify
            jobsAvailable: root.jobsAvailable
            undoingReview: root.undoingReview
            onJobCommandRequested: (command, job) => root.runJob(command, job)
            onCommandRequested: command => root.run(command, bottom)
            onRecoveryRequested: setup.focusRecovery(false)
            onRecheckRequested: root.requestRetry()
        }
    }
}
