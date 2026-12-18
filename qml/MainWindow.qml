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
    readonly property var browseView: browseController ? JSON.parse(browseController.view) : ({})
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

    readonly property var openedUpdate: JSON.parse(jobController.openedUpdate ?? '{"id":"","job":null}')
    readonly property var analysisHistory: JSON.parse(jobController.analysisHistory ?? '{"rows":[],"more":false}')
    readonly property var analysisSetup: JSON.parse(jobController.analysisSetup ?? "{}")
    property string importJobId: ""
    property string importView: "photos"
    property var importLimitDraft: null
    property bool importReimportDraft: true
    property string analysisJobId: ""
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
    readonly property bool analysisActive: destinations[selectedDestination].id === "open_analyze"
    readonly property bool browseActive: destinations[selectedDestination].id === "open_browse"
    readonly property bool timelineHasFocus: mainCommandsAvailable && browseActive && !browserOpen
        && (workspace.listItem as BrowseTimeline)?.timelineHasFocus === true
    readonly property bool importUpgrade: ["upgrade_required", "upgrading"].includes(queue.state)
    readonly property var selectedJob: !browserOpen && jobsAvailable
        ? (analysisActive || (importActive && importView === "history") ? openedImport.job
            : updateActive ? openedUpdate.job : null) : null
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
    readonly property bool consentOpen: (setup.confirmation?.visible ?? false) || cancelSheet.visible
        || capturePlaceSheet.visible
        || ((workspace.listItem as ImportHistory)?.confirmationOpen ?? false)
        || ((workspace.contentItem as BrowseDetails)?.confirmationOpen ?? false)
        || ((workspace.listItem as BrowseTimeline)?.confirmationOpen ?? false)
        || pickerOpen
    readonly property bool settingsWindowActive: settings.visible && settings.active
    readonly property bool mainWindowActive: active && !settingsWindowActive
    readonly property bool mainCommandsAvailable: mainWindowActive && !consentOpen && !shuttingDown
    readonly property bool settingsAvailable: (mainWindowActive || settingsWindowActive) && !consentOpen && !shuttingDown
    readonly property Window commandWindow: settingsWindowActive ? settings : root
    property Component destinationList
    property bool foregroundRecovery: true
    property bool shuttingDown: false
    property bool pickerOpen: false
    property Item settingsInvoker
    property int selectedDestination: 0
    readonly property var destinations: [
        {id: "open_search", label: qsTr("Search"), menu: qsTr("Open Search"), icon: "search", description: qsTr("Photo search will be available here.")},
        {id: "open_browse", label: qsTr("Browse"), menu: qsTr("Open Browse"), icon: "browse", description: ""},
        {id: "open_graph", label: qsTr("Traverse"), menu: qsTr("Open Traverse"), icon: "graph", description: qsTr("Graph exploration will be available here.")},
        {id: "open_import", label: qsTr("Import"), menu: qsTr("Open Import"), icon: "import", description: ""},
        {id: "open_update_library", label: qsTr("Update"), menu: qsTr("Open Update"), icon: "update", description: qsTr("Library updates will be available here.")},
        {id: "open_analyze", label: qsTr("Analyze"), menu: qsTr("Open Analyze"), icon: "analyze", description: qsTr("Photo and video analysis will be available here.")},
        {id: "open_review", label: qsTr("Review"), menu: qsTr("Open Review"), icon: "review", description: qsTr("Graph review will be available here.")}
    ]
    signal retryRequested()
    signal setupConfirmed()
    signal setupCanceled()

    function revealInBrowse(id: string, account: string): void {
        if (libraryState === "ready" && browseController) {
            browserOpen = false
            selectedDestination = destinations.findIndex(entry => entry.id === "open_browse")
            browseController.reveal(id, account)
            Qt.callLater(focusBrowse)
        }
    }

    function focusBrowse(): void {
        if (browseActive && !browserOpen && mainWindowActive && !consentOpen)
            (workspace.listItem as BrowseTimeline)?.focusTimeline()
    }

    function run(command: string, source: Item): void {
        if (command === "open_settings" && settingsAvailable) {
            if (mainWindowActive)
                settingsInvoker = source ?? activeFocusItem
            settings.open()
        } else if (mainCommandsAvailable) {
            const destination = destinations.findIndex(entry => entry.id === command)
            const tab = bottom.tabs.findIndex(entry => entry.show === command)
            if (command === "open_google_photos") {
                openBrowser()
            } else if (command === "close_google_photos") {
                closeBrowser()
            } else if (destination >= 0) {
                browserOpen = false
                selectedDestination = destination
                if (analysisActive)
                    showAnalysis(analysisJobId)
                else if (importActive && showingAnalysisJob)
                    restoreImportSelection()
                if (browseActive)
                    Qt.callLater(focusBrowse)
            } else if (tab >= 0) {
                bottom.expand(tab)
                if (!source)
                    bottom.focusTab()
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
    function runJob(command: string, job: var): void {
        if (!mainCommandsAvailable)
            return
        if (command === "view_progress" && job?.kind === "remove") {
            // A removal has no progress page: show the library it changes.
            browserOpen = false
            run("open_browse", null)
        } else if (command === "new_analysis" || command === "view_progress" && job?.kind === "analyze") {
            browserOpen = false
            showAnalysis(command === "new_analysis" ? "" : job.id)
        } else if (command === "new_update" || command === "view_progress" && job?.kind === "update") {
            browserOpen = false
            showUpdate(command === "new_update" ? "" : job.id)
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

    function showAnalysis(jobId: string): void {
        selectedDestination = destinations.findIndex(entry => entry.id === "open_analyze")
        analysisJobId = jobId
        showingAnalysisJob = true
        jobController.open(jobId)
        if (jobId === "" && jobsAvailable)
            jobController.estimateAnalysis("")
        Qt.callLater(focusAnalysis)
    }

    function focusAnalysis(): void {
        if (!analysisActive || browserOpen || !mainWindowActive || consentOpen)
            return
        if (analysisJobId !== "")
            (workspace.listItem as ImportHistory)?.focusSelection()
        else
            (workspace.contentItem as AnalyzeSetup)?.focusFirst()
    }

    function showUpdate(jobId: string): void {
        selectedDestination = destinations.findIndex(entry => entry.id === "open_update_library")
        jobController.openUpdate(jobId)
        Qt.callLater(() => (workspace.listItem as ImportHistory)?.focusSelection())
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
            if (restoreFocus && root.browseActive)
                Qt.callLater(root.focusBrowse)
        }
    }

    onJobsAvailableChanged: {
        if (analysisActive && jobsAvailable && analysisJobId === "")
            jobController.estimateAnalysis("")
    }

    Connections {
        target: root.jobController

        function onJobChanged(job: string): void {
            const saved = JSON.parse(job)
            bottom.recordJob(saved)
            if (root.analysisActive && root.analysisJobId === "" && saved.state === "done")
                root.jobController.estimateAnalysis((workspace.contentItem as AnalyzeSetup)?.account ?? "")
            if (saved.kind === "remove" && saved.state === "done"
                    && (saved.analysisProgress?.succeeded ?? 0) > 0) {
                root.browseController?.refresh()
                root.jobController.refreshReports()
                if (root.browseActive)
                    (workspace.contentItem as BrowseDetails)?.refreshRemovedItems()
            } else if (root.browseActive && (saved.calls?.described ?? 0) > 0) {
                root.browseController?.refresh()
            }
        }
        function onStarted(id: string): void {
            root.importAccount = ""
            root.importLimitDraft = null
            root.importReimportDraft = true
            if (root.importActive)
                root.showImport(id)
        }
        function onImportHistoryDeleted(id: string): void {
            if (root.importJobId === id)
                root.importJobId = ""
        }
        function onStartedAnalysis(id: string): void {
            if (root.analysisActive)
                root.showAnalysis(id)
        }
        function onStartedUpdate(id: string): void {
            if (root.browserOpen || root.updateActive)
                root.jobController.openUpdate(id)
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
            slideshow: JSON.parse(root.jobController.slideshow ?? "{}")
            calls: root.importSelection
            upgradeRequired: root.importUpgrade
            separatorColor: root.separatorColor
            onCloseRequested: root.run("close_google_photos", null)
            onProgressRequested: session => root.runJob("view_progress", session)
            onAnalyzeRequested: root.runJob("new_analysis", null)
        }
    }

    Component {
        id: browseListPane

        BrowseTimeline {
            controller: root.browseController
        }
    }

    Component {
        id: browseViewBarPane

        BrowseViewBar {
            order: root.browseView.order ?? "capture"
            enabledViews: root.browseView.status !== "unavailable"
            onChosen: order => root.browseController.setOrder(order)
        }
    }

    Component {
        id: importViewBarPane

        WorkspaceViewBar {
            objectName: "importViewBar"
            Accessible.name: qsTr("Import views")
            selectedView: root.importView
            enabledViews: root.jobsAvailable
            views: [
                {id: "photos", name: "importPhotosView", label: qsTr("Import Photos"), icon: "icons/import_photos.png"},
                {id: "history", name: "importHistoryView", label: qsTr("Import History"), icon: "icons/import_history.png"},
            ]
            onChosen: view => {
                root.importView = view
                Qt.callLater(root.focusImport)
            }
        }
    }

    Component {
        id: captureDateTreePane

        CaptureDateTree {
            controller: root.browseController
            view: root.browseView
        }
    }

    Component {
        id: browseDetailsPane

        BrowseDetails {
            controller: root.browseController
            upgradeRequired: root.importUpgrade
        }
    }

    Component {
        id: analysisListPane

        ImportHistory {
            analysis: true
            history: root.analysisHistory
            jobs: root.activeJobs.jobs
            openId: root.analysisJobId
            onCommandRequested: (command, job) => root.runJob(command, job)
            onMoreRequested: root.jobController.moreAnalysisHistory()
        }
    }

    Component {
        id: analysisSetupPane

        AnalyzeSetup {
            setup: root.analysisSetup
            defaultLimit: root.importSelection.callLimit ?? 10000
            onEstimateRequested: account => root.jobController.estimateAnalysis(account)
            onStartRequested: (account, all, limit) => root.jobController.startAnalysis(account, all, limit)
            onImportRequested: root.showImport("")
        }
    }

    Component {
        id: analysisProgressPane

        AnalyzeProgress {
            job: root.openedImport.job
            issues: root.importIssues.failed
            defaultLimit: root.importSelection.callLimit ?? 10000
            available: root.jobsAvailable
            onCommandRequested: (command, job) => root.runJob(command, job)
            onMoreIssuesRequested: root.jobController.moreIssues(true)
            onFocusLeft: root.focusAnalysis()
        }
    }

    Component {
        id: importListPane

        ImportHistory {
            history: root.importHistory
            jobs: root.activeJobs.jobs
            openId: root.openedImport.id
            deletionAvailable: root.jobsAvailable
            onCommandRequested: (command, job) => root.runJob(command, job)
            onMoreRequested: root.jobController.moreHistory()
            onDeleteRequested: id => root.jobController.deleteImportHistory(id)
        }
    }

    Component {
        id: updateListPane

        ImportHistory {
            update: true
            history: root.updateHistory
            jobs: root.activeJobs.jobs
            openId: root.openedUpdate.id
            onCommandRequested: (command, job) => root.runJob(command, job)
            onMoreRequested: root.jobController.moreUpdateHistory()
        }
    }

    Component {
        id: updateSetupPane

        UpdateSetup {
            browseController: root.browseController
            viewer: JSON.parse(root.viewerController?.view ?? "{}")
            onOpenBrowserRequested: root.openBrowser()
            onConfirmRequested: (account, document) => root.viewerController?.confirmAccount(account, document)
        }
    }

    Component {
        id: updateProgressPane

        UpdateProgress {
            job: root.openedUpdate.job
            geoapify: root.geoapify
            defaultLimit: root.importSelection.callLimit ?? 10000
            available: root.jobsAvailable
            confirmed: root.openedUpdate.confirmed ?? ({rows: []})
            likely: root.openedUpdate.likely ?? ({rows: []})
            failed: root.openedUpdate.failed ?? ({rows: []})
            notices: root.openedUpdate.notices ?? ({rows: []})
            onCommandRequested: (command, job) => root.runJob(command, job)
            onMoreCopiesRequested: likely => root.jobController.moreUpdateCopies(likely)
            onMoreIssuesRequested: failed => root.jobController.moreViewerIssues(failed)
        }
    }

    Component {
        id: importProgressPane

        ImportProgress {
            job: root.openedImport.job
            geoapify: root.geoapify
            issues: root.importIssues
            duplicates: root.importDuplicates
            chooseError: root.openedImport.chooseError ?? ""
            defaultLimit: root.importSelection.callLimit ?? 10000
            available: root.jobsAvailable
            onCommandRequested: (command, job) => root.runJob(command, job)
            onMoreIssuesRequested: failed => root.jobController.moreIssues(failed)
            onMoreDuplicatesRequested: root.jobController.moreDuplicates()
        }
    }

    Component {
        id: importSetupPane

        ImportSetup {
            setup: root.importSelection
            validAccount: address => root.jobController.validAccount(address)
            queueBusy: root.activeJobs.jobs.some(job => job.state === "running" || job.state === "queued")
            available: root.jobsAvailable
            limitDraft: root.importLimitDraft
            reimportDraft: root.importReimportDraft
            onExportRequested: Qt.callLater(root.chooseImportExport)
            onStartRequested: (account, limit, reimport) => root.jobController.start(account, limit, reimport)
            onLimitEdited: value => root.importLimitDraft = value
            onReimportEdited: value => root.importReimportDraft = value
            onAccountChanged: root.importAccount = account
            Component.onCompleted: account = root.importAccount
        }
    }

    Component {
        id: importHistoryEmptyPane

        Label {
            objectName: "importHistoryEmpty"
            horizontalAlignment: Text.AlignHCenter
            verticalAlignment: Text.AlignVCenter
            color: root.mutedText
            text: root.importHistory.rows.length > 0 ? qsTr("Select an import to see its progress.")
                : qsTr("No import history yet. Use Import Photos to start an import.")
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
    }

    SettingsWindow {
        id: settings
        transientParent: root
        controller: root.settingsController
        chooseFolder: () => root.chooseFolder()
        onClosing: {
            Qt.callLater(root.restoreMainFocus)
            if (root.analysisActive && root.analysisJobId === "" && root.jobsAvailable)
                root.jobController.estimateAnalysis((workspace.contentItem as AnalyzeSetup)?.account ?? "")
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
                            text: qsTr("Open Settings (⌘,)")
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
                            : root.browseActive && root.browseController ? browseViewBarPane
                            : root.importActive ? importViewBarPane : null
                        sidePanel: visible && root.browseActive && root.browseController
                            && root.browseView.order !== "viewer" ? captureDateTreePane : null
                        listContent: !visible ? null
                            : root.browseActive && root.browseController ? browseListPane
                            : root.updateActive && root.jobsAvailable ? updateListPane
                            : root.analysisActive && root.jobsAvailable ? analysisListPane
                            : root.importActive ? (root.jobsAvailable && root.importView === "history" ? importListPane : null)
                            : root.destinationList
                        destinationContent: root.browseActive && root.browseController ? browseDetailsPane
                            : root.updateActive && root.jobsAvailable ? (root.openedUpdate.job ? updateProgressPane : updateSetupPane)
                            : root.analysisActive && root.jobsAvailable
                                ? (root.analysisJobId === "" ? analysisSetupPane
                                    : root.openedImport.job?.kind === "analyze" ? analysisProgressPane : placeholderPane)
                            : !root.importActive ? placeholderPane
                            : root.importUpgrade ? libraryUpgradePane
                            : !root.jobsAvailable ? placeholderPane
                            : root.importView === "photos" ? importSetupPane
                            : root.openedImport.job?.kind === "import" ? importProgressPane
                            : root.openedImport.id === "" ? importHistoryEmptyPane : placeholderPane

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
            onJobCommandRequested: (command, job) => root.runJob(command, job)
            onCommandRequested: command => root.run(command, bottom)
            onRecoveryRequested: setup.focusRecovery(false)
            onRecheckRequested: root.requestRetry()
        }
    }
}
