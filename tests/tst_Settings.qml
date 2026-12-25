import QtQuick
import QtTest

Item {
    id: host

    width: 700
    height: 450

    StubSettings { id: stub }
    TextMetrics { id: metrics }

    TestCase {
        id: test
        name: "Settings"
        when: windowShown
        property var settings: null
        property var component: null
        property string picked: "[]"
        property int pickerRequests: 0

        function init() {
            stub.reset()
            picked = "[]"
            pickerRequests = 0
            component = Qt.createComponent(Qt.resolvedUrl("../qml/SettingsWindow.qml"))
            verify(component.status === Component.Ready, component.errorString())
            settings = component.createObject(null, {
                controller: stub,
                chooseFolder: () => { test.pickerRequests += 1; return test.picked }
            })
            verify(!!settings, "Component exists")
            settings.open()
            tryCompare(settings, "visible", true)
            settings.requestActivate()
            tryCompare(settings, "active", true)
        }

        function cleanup() {
            if (settings) {
                settings.close()
                settings.destroy()
                settings = null
            }
            if (component)
                component.destroy()
        }

        function named(name, index) {
            const found = []
            const visit = item => {
                if (item.objectName === name && item.visible)
                    found.push(item)
                for (const child of item.children)
                    visit(child)
            }
            visit(settings.contentItem)
            verify(found.length > (index ?? 0), name + " exists")
            return found[index ?? 0]
        }

        function count(name) {
            let total = 0
            const visit = item => {
                if (item.objectName === name && item.visible)
                    total += 1
                for (const child of item.children)
                    visit(child)
            }
            visit(settings.contentItem)
            return total
        }

        function lastCall() {
            return stub.calls[stub.calls.length - 1]
        }

        function addSavedBackend(alias, type) {
            settings.selectedCategory = "backendSettings"
            named("addBackendButton").clicked()
            const id = stub.state.backends[stub.state.backends.length - 1].id
            if (type !== "codex")
                stub.setType(id, type)
            stub.setAlias(id, alias)
            return id
        }

        function shortcutRow(id) {
            settings.selectedCategory = "shortcutSettings"
            tryVerify(() => count("shortcutRow:" + id) === 1)
            return named("shortcutRow:" + id)
        }

        function within(row, name, index) {
            const found = []
            const visit = item => {
                if (item.objectName === name && item.visible)
                    found.push(item)
                item.children.forEach(visit)
            }
            visit(row)
            return found[index ?? 0] ?? null
        }

        function editor() {
            return findChild(settings, "shortcutEditor")
        }

        function test_shortcutTableRemovesAndResetsAtOnce() {
            const row = shortcutRow("find_photos")
            compare(within(row, "originalShortcuts").text, "Ctrl+F")
            compare(within(row, "currentShortcut").text, "Ctrl+F")
            verify(!within(row, "resetShortcutButton").enabled)
            within(row, "removeShortcutButton").clicked()
            compare(lastCall().args, ["find_photos", "[]"])
            tryVerify(() => within(row, "currentShortcut")?.text === "None")
            compare(within(row, "originalShortcuts").text, "Ctrl+F")
            tryVerify(() => within(row, "currentShortcut").activeFocus)
            within(row, "resetShortcutButton").clicked()
            compare(lastCall().args, ["find_photos", ""])
            tryVerify(() => within(row, "currentShortcut")?.text === "Ctrl+F")
            compare(within(shortcutRow("undo_transfer"), "shortcutContext").text, "Decided moves")
            // A long explanation wraps and leaves the columns aligned.
            const long = within(shortcutRow("open_browse"), "originalShortcuts")
            compare(long.mapToItem(null, 0, 0).x, within(row, "originalShortcuts").mapToItem(null, 0, 0).x)
            compare(count("settingsScroll"), 0)

            stub.failShortcuts = true
            within(row, "removeShortcutButton").clicked()
            verify(named("shortcutMessage").text.includes("could not be saved"))
            compare(within(row, "currentShortcut").text, "Ctrl+F")
        }

        function test_shortcutEditorRecordsReplacesAndCancels() {
            const row = shortcutRow("open_browse")
            within(row, "addShortcutButton").clicked()
            tryCompare(editor(), "opened", true)
            verify(settings.recordingShortcut)
            const recorder = findChild(editor().contentItem, "shortcutRecorder")
            tryCompare(recorder, "activeFocus", true)

            // A conflict names the other action and keeps recording.
            keyClick(Qt.Key_F, Qt.ControlModifier)
            compare(findChild(editor().contentItem, "shortcutEditorMessage").text, "Ctrl+F is used by Find photos.")
            verify(settings.recordingShortcut)
            keyClick(Qt.Key_B, Qt.ControlModifier)
            verify(!settings.recordingShortcut)
            compare(editor().draft, ["Ctrl+B"])
            compare(stub.bindings.open_browse, undefined)

            // Escape ends the recording first, and then closes the sheet.
            findChild(editor().contentItem, "recordShortcut").clicked()
            keyClick(Qt.Key_Escape)
            verify(!settings.recordingShortcut)
            verify(editor().opened)
            findChild(editor(), "applyShortcuts").clicked()
            tryCompare(editor(), "visible", false)
            compare(stub.bindings.open_browse, ["Ctrl+B"])
            tryVerify(() => within(row, "currentShortcut").activeFocus)

            within(row, "currentShortcut").clicked()
            tryCompare(editor(), "opened", true)
            findChild(editor().contentItem, "replaceShortcut").clicked()
            keyClick(Qt.Key_J, Qt.ControlModifier)
            compare(editor().draft, ["Ctrl+J"])
            findChild(editor(), "cancelShortcuts").clicked()
            tryCompare(editor(), "visible", false)
            compare(stub.bindings.open_browse, ["Ctrl+B"])
        }

        function test_opensAndClosesTheController() {
            compare(stub.calls[0].name, "open")
            settings.close()
            compare(lastCall().name, "close")
        }

        function test_geoapifyUsageShowsCreditsAndRetryTime() {
            compare(settings.selectedCategory, "importSettings")
            compare(count("callLimitField"), 0)
            const lookup = named("lookUpCapturePlaces")
            verify(lookup.checked)
            mouseClick(lookup)
            compare(lastCall().name, "setLookUpCapturePlaces")
            compare(lastCall().args, [false])
            verify(!lookup.checked)
            const originals = named("showOriginalPhotos")
            verify(originals.checked)
            mouseClick(originals)
            compare(lastCall().name, "setShowOriginalPhotos")
            compare(lastCall().args, [false])
            tryCompare(originals, "checked", false)
            stub.failOriginalPhotos = true
            mouseClick(originals)
            compare(lastCall().args, [true])
            verify(!originals.checked, "a failed save keeps the saved value")
            stub.failOriginalPhotos = false
            compare(named("geoapifyCredits").text, "Geoapify usage is unavailable.")
            stub.usage = {available: 0, next: Date.now() + 60000, providerRetryUnknown: false}
            tryVerify(() => named("geoapifyCredits").text.startsWith("0 of 3,000 credits available"))
            compare(named("geoapifyRetry").text, "Next lookup at " + new Date(stub.usage.next).toLocaleString(Qt.locale(), Locale.ShortFormat))
            stub.usage = {available: 12, next: null, providerRetryUnknown: true}
            tryCompare(named("geoapifyRetry"), "text", "Geoapify retry time unavailable.")
            verify(named("geoapifyCredits").text.startsWith("12 of 3,000 credits available"))
        }

        function test_turnsWebSearchOnAndExplainsIt() {
            settings.selectedCategory = "webSettings"
            const web = named("webSearchSwitch")
            verify(!web.checked)
            verify(web.enabled)
            verify(named("webSearchPrivacy").text.includes("names"))
            mouseClick(web)
            compare(lastCall().name, "setWebSearch")
            compare(lastCall().args, [true])
            verify(web.checked)
            // A change that isn't saved goes back.
            stub.failWebSearch = true
            mouseClick(web)
            compare(lastCall().args, [false])
            tryCompare(web, "checked", true)
        }

        function test_webSearchWaitsForASafeBackend() {
            settings.selectedCategory = "webSettings"
            stub.update(next => { next.webSearch = true; next.webSearchBlocked = "work-codex" })
            const web = named("webSearchSwitch")
            verify(!web.enabled)
            verify(!web.checked)
            verify(named("webSearchBlocked").text.includes("work-codex"))
            stub.update(next => next.webSearchBlocked = "")
            verify(web.enabled)
            verify(web.checked)
            compare(count("webSearchBlocked"), 0)
        }

        function test_showsAndTestsBothSearchServices() {
            stub.webServices = {key: false, tavily: "", wikipedia: ""}
            settings.selectedCategory = "webSettings"
            const tavily = named("tavilyState")
            const wikipedia = named("wikipediaState")
            const button = named("testWebSearch")
            verify(tavily.text.includes("config.backend.tavily.api_key"))
            verify(tavily.text.includes("Wikipedia"))
            stub.webServices = {key: true, tavily: "", wikipedia: ""}
            tryVerify(() => tavily.text.includes("Key found"))
            verify(named("webSearchTestNote").text.includes("one Tavily search"))

            mouseClick(button)
            compare(lastCall().name, "testWebSearch")
            verify(tavily.text.includes("Testing"))
            verify(!button.enabled)
            for (const [code, text] of [["refused", "refused"], ["exhausted", "no searches left"],
                    ["busy", "busy"], ["unavailable", "didn't answer"], ["unsent", "connect"]]) {
                stub.webServices = {key: true, tavily: code, wikipedia: "ok"}
                tryVerify(() => tavily.text.includes(text), 5000, code)
                verify(wikipedia.text.includes("Working"))
            }
            stub.webServices = {key: true, tavily: "ok", wikipedia: "unavailable"}
            tryVerify(() => tavily.text.includes("Working"))
            verify(wikipedia.text.includes("didn't answer"))
            verify(button.enabled)
        }

        function test_showsAndClearsTheWebCache() {
            const folder = "/Volumes/" + "a-long-folder-name/".repeat(20) + "databases/neo4j"
            stub.cache = {state: "ready", saved: {location: folder, searches: 1234, held: 0, bytes: 2500000}}
            settings.selectedCategory = "webSettings"
            verify(stub.calls.some(entry => entry.name === "readWebCache"))
            const button = named("clearWebCache")
            const location = named("webCacheLocation")
            compare(named("webCacheSize").text, "2.5 MB")
            compare(named("webCacheSearches").text, Number(1234).toLocaleString(Qt.locale(), "f", 0))
            // The whole path shows on several lines, inside the page.
            compare(location.text, folder)
            tryVerify(() => location.lineCount > 1)
            verify(location.contentWidth <= location.width)
            const page = named("settingsScroll")
            verify(location.mapToItem(page, location.width, 0).x <= page.width)

            const scroll = page.contentItem
            scroll.contentY = Math.max(0, scroll.contentHeight - scroll.height)
            mouseClick(button)
            tryVerify(() => shown("keepWebCache")?.activeFocus ?? false)
            mouseClick(shown("keepWebCache"))
            tryVerify(() => shown("keepWebCache") === null)
            verify(!stub.calls.some(entry => entry.name === "clearWebCache"))

            mouseClick(button)
            tryVerify(() => shown("confirmClearWebCache") !== null)
            mouseClick(shown("confirmClearWebCache"))
            compare(lastCall().name, "clearWebCache")
            verify(!button.enabled)
            // The progress stays until the work ends.
            tryVerify(() => shown("webCacheProgress") !== null)
            verify(shown("webCacheProgress").indeterminate)
            keyClick(Qt.Key_Escape)
            stub.cache = {state: "clearing", saved: stub.cache.saved, cleared: 500}
            tryVerify(() => !shown("webCacheProgress").indeterminate)
            compare(shown("webCacheProgress").value, 500)
            compare(shown("webCacheProgress").to, 1234)
            stub.cache = {state: "clear_failed", saved: stub.cache.saved}
            tryVerify(() => count("webCacheError") === 1)
            tryVerify(() => shown("webCacheProgress") === null)
            verify(button.enabled)

            // What an unfinished job needs can't be cleared.
            stub.cache = {state: "ready", saved: {location: folder, searches: 2, held: 2, bytes: 900}}
            tryVerify(() => count("webCacheHeld") === 1)
            verify(!button.enabled)
            compare(count("webCacheError"), 0)
            stub.cache = {state: "read_failed", saved: null}
            tryVerify(() => count("webCacheError") === 1)
            compare(count("webCacheSize"), 0)
            verify(!button.enabled)
        }

        function test_addsAndEditsBackendRows() {
            settings.selectedCategory = "backendSettings"
            mouseClick(named("addBackendButton"))
            compare(lastCall().name, "addBackend")
            tryVerify(() => named("typeBox").activeFocus)

            const alias = named("aliasField")
            mouseClick(alias)
            keyClick(Qt.Key_A)
            keyClick(Qt.Key_Space)
            compare(lastCall().name, "setAlias")
            compare(lastCall().args, ["b1", "a "])
            tryCompare(named("backendError"), "text", "Use only letters, digits, underscores, and hyphens.")
            keyClick(Qt.Key_Backspace)
            compare(stub.state.backends[0].saved, true)
            compare(count("backendError"), 0)
            compare(alias.activeFocus, true)

            mouseClick(named("removeBackendButton"))
            compare(lastCall().args, ["b1"])
            compare(count("aliasField"), 0)
        }

        function test_showsTheFourTypesInAWideSelector() {
            addSavedBackend("main", "codex")
            compare(named("typeHeader").width, 300)
            const box = named("typeBox")
            compare(box.width, 300)
            const labels = []
            for (let index = 0; index < box.count; ++index)
                labels.push(box.textAt(index))
            compare(labels, ["Codex App Server - Remote", "Claude Code print mode - Remote",
                "Ollama native chat - Local", "oMLX Chat Completions - Local"])
            metrics.font = box.font
            for (const label of labels) {
                metrics.text = label
                verify(metrics.advanceWidth + box.leftPadding + box.rightPadding <= box.width, label + " fits")
            }
        }

        function test_showsProfileHomeForCodexOnly() {
            const id = addSavedBackend("main", "codex")
            verify(named("profileHomeField").visible)
            const button = named("chooseFolderButton")

            mouseClick(button)
            compare(pickerRequests, 1)
            verify(!stub.calls.some(entry => entry.name === "setProfileHome"), "Cancel keeps the field")
            picked = JSON.stringify(["/Users/owner/Codex Home"])
            mouseClick(button)
            compare(lastCall().args, [id, "/Users/owner/Codex Home"])
            tryCompare(named("profileHomeField"), "text", "/Users/owner/Codex Home")
            compare(button.activeFocus, true)

            const field = named("profileHomeField")
            field.forceActiveFocus()
            field.selectAll()
            keyClick(Qt.Key_R)
            keyClick(Qt.Key_Return)
            compare(lastCall().args, [id, "r"])
            tryCompare(named("backendError"), "text", "Enter a full path that starts with / or ~/.")

            stub.setType(id, "claude_code")
            compare(stub.state.backends[0].type, "claude_code")
            compare(count("profileHomeField"), 0)
            compare(count("chooseFolderButton"), 0)

            stub.setType(id, "codex")
            compare(named("profileHomeField").placeholderText, "~/.codex")
            verify(named("chooseFolderButton").visible)
            stub.setType(id, "omlx")
            compare(count("profileHomeField"), 0)
        }

        /// A visible item anywhere in the window, popups included, or null.
        function shown(name) {
            let found = null
            const visit = item => {
                if (item.objectName === name && item.visible)
                    found = found ?? item
                for (const child of item.children)
                    visit(child)
            }
            // The topmost item holds both the content and the popup overlay.
            let top = settings.contentItem
            while (top.parent)
                top = top.parent
            visit(top)
            return found
        }

        function inOverlay(name) {
            const found = shown(name)
            verify(found !== null, name + " exists")
            return found
        }

        function openSheet(field, index) {
            const button = named("moreButton", index ?? 0)
            mouseClick(button)
            const menu = button.data.find(entry => entry.objectName === "moreMenu")
            tryCompare(menu, "opened", true)
            compare(menu.itemAt(0).text, "Settings…")
            menu.itemAt(0).click()
            tryVerify(() => shown(field) !== null)
        }

        function openOllamaSettings() { openSheet("ollamaHostField") }

        function test_editsOllamaSettingsFromTheMoreMenu() {
            addSavedBackend("main", "codex")
            compare(count("moreButton"), 0)
            const id = addSavedBackend("local", "ollama")
            compare(count("moreButton"), 1)
            compare(named("moreButton").Accessible.name, "More actions for backend local")

            openOllamaSettings()
            compare(inOverlay("ollamaSheetTitle").text, "Settings for local")
            const hostField = inOverlay("ollamaHostField")
            const portField = inOverlay("ollamaPortField")
            const thinkBox = inOverlay("ollamaThinkBox")
            compare(hostField.text, "127.0.0.1")
            compare(portField.text, "8186")
            compare(thinkBox.checked, false)
            tryVerify(() => hostField.activeFocus)

            hostField.text = "192.168.1.5"
            mouseClick(inOverlay("saveOllamaSettings"))
            compare(lastCall().args, [id, "192.168.1.5", "8186", false])
            verify(shown("ollamaHostField") !== null, "An error keeps the sheet open")
            compare(inOverlay("ollamaHostError").text,
                "Use an address on this Mac, such as 127.0.0.1 or localhost.")

            hostField.text = "localhost"
            portField.text = "0"
            mouseClick(inOverlay("saveOllamaSettings"))
            compare(inOverlay("ollamaPortError").text, "Enter a port from 1 to 65535.")
            verify(portField.activeFocus)

            portField.text = "11434"
            mouseClick(thinkBox)
            mouseClick(inOverlay("saveOllamaSettings"))
            compare(lastCall().args, [id, "localhost", "11434", true])
            tryVerify(() => shown("ollamaHostField") === null)
            compare(stub.state.backends[1].port, "11434")

            openOllamaSettings()
            compare(inOverlay("ollamaPortField").text, "11434")
            compare(inOverlay("ollamaThinkBox").checked, true)
            mouseClick(inOverlay("restoreOllamaDefaults"))
            compare(inOverlay("ollamaHostField").text, "127.0.0.1")
            compare(inOverlay("ollamaPortField").text, "8186")
            compare(inOverlay("ollamaThinkBox").checked, false)
            const calls = stub.calls.length
            mouseClick(inOverlay("cancelOllamaSettings"))
            tryVerify(() => shown("ollamaHostField") === null)
            compare(stub.calls.length, calls, "Cancel saves nothing")
            compare(stub.state.backends[1].port, "11434")
        }

        function test_editsOmlxSettingsFromTheMoreMenu() {
            addSavedBackend("main", "codex")
            addSavedBackend("local", "ollama")
            const id = addSavedBackend("mlx", "omlx")
            compare(count("moreButton"), 2)

            openSheet("omlxHostField", 1)
            compare(inOverlay("omlxSheetTitle").text, "Settings for mlx")
            const hostField = inOverlay("omlxHostField")
            const portField = inOverlay("omlxPortField")
            const thinkBox = inOverlay("omlxThinkBox")
            compare(hostField.text, "127.0.0.1")
            compare(portField.text, "8196")
            compare(thinkBox.checked, false)
            compare(shown("ollamaHostField"), null)

            hostField.text = "localhost"
            mouseClick(inOverlay("saveOmlxSettings"))
            compare(lastCall().name, "setOmlx")
            compare(lastCall().args, [id, "localhost", "8196", false])
            compare(inOverlay("omlxHostError").text,
                "Enter an IP address such as 127.0.0.1, not a name such as localhost.")

            hostField.text = "127.0.0.1"
            portField.text = "65536"
            mouseClick(inOverlay("saveOmlxSettings"))
            compare(inOverlay("omlxPortError").text, "Enter a port from 1 to 65535.")

            portField.text = "9000"
            mouseClick(thinkBox)
            mouseClick(inOverlay("saveOmlxSettings"))
            compare(lastCall().args, [id, "127.0.0.1", "9000", true])
            tryVerify(() => shown("omlxHostField") === null)
            compare(stub.state.backends[2].port, "9000")

            openSheet("omlxHostField", 1)
            mouseClick(inOverlay("restoreOmlxDefaults"))
            compare(inOverlay("omlxHostField").text, "127.0.0.1")
            compare(inOverlay("omlxPortField").text, "8196")
            compare(inOverlay("omlxThinkBox").checked, false)
            const calls = stub.calls.length
            mouseClick(inOverlay("cancelOmlxSettings"))
            tryVerify(() => shown("omlxHostField") === null)
            compare(stub.calls.length, calls, "Cancel saves nothing")
            compare(stub.state.backends[2].port, "9000")
        }

        function scrollTo(item) {
            const flick = named("settingsScroll").contentItem
            tryVerify(() => flick.contentHeight >= item.mapToItem(flick.contentItem, 0, 0).y + item.height)
            const y = item.mapToItem(flick.contentItem, 0, 0).y
            flick.contentY = Math.max(0, Math.min(y - 20, flick.contentHeight - flick.height))
            tryVerify(() => item.mapToItem(settings.contentItem, 0, 0).y + item.height <= settings.height)
        }

        function test_assignsModelsAndCopiesSelectedTask() {
            const codex = addSavedBackend("main", "codex")
            const claude = addSavedBackend("claude", "claude_code")
            stub.state.backends[0].models = [
                {id: "shared", name: "Model with a longer descriptive name", efforts: ["off", "low", "high"], defaultEffort: "high"}
            ]
            stub.publish()
            mouseClick(named("taskSettings"))
            tryCompare(settings, "selectedCategory", "taskSettings")
            compare(count("taskStatus"), 6)
            const photo = "photo_description"
            const video = "video_description"
            const base = "modelNode:" + photo + ":"
            const disclosure = "modelDisclosure:" + photo + ":"
            const calls = stub.calls.length
            mouseClick(named(disclosure + JSON.stringify([codex])))
            compare(stub.calls.length, calls)
            tryCompare(named(base + JSON.stringify([codex, "shared"])), "selected", false)
            compare(count("modelNode:" + video + ":" + JSON.stringify([codex, "shared"])), 0)
            mouseClick(named(base + JSON.stringify([codex, "shared"])))
            tryVerify(() => stub.state.tasks[0].model === "shared")
            compare(lastCall().args, [photo, codex, "shared"])
            tryCompare(named("taskStatus"), "text", "Supported.")
            tryCompare(named("taskEffortBox"), "currentValue", "high")
            const effort = named("taskEffortBox")
            compare(effort.textAt(0), "Off")
            mouseClick(effort)
            tryVerify(() => effort.popup.visible)
            mouseClick(effort.popup.contentItem.itemAtIndex(0))
            tryCompare(effort, "currentValue", "off")
            compare(lastCall().args, [photo, "off"])
            verify(named(base + JSON.stringify([codex, "shared"])).selected)

            stub.state.backends[0].listing = "list_unavailable"
            stub.state.backends[0].models = []
            stub.publish()
            tryVerify(() => named(base + JSON.stringify([codex, "shared"])).selected)
            compare(stub.state.tasks[0].model, "shared")
            verify(!named("applyAllButton").enabled)

            const radio = named("copyTaskRadio:answer")
            stub.assign("answer", claude)
            scrollTo(radio)
            const beforeRadio = stub.calls.length
            mouseClick(radio)
            tryCompare(radio, "checked", true)
            compare(stub.calls.length, beforeRadio)
            const apply = named("applyAllButton")
            tryCompare(apply, "enabled", true)
            scrollTo(apply)
            mouseClick(apply)
            tryVerify(() => stub.state.tasks[0].backend === claude)
            compare(lastCall().name, "copyTaskAssignment")
            compare(lastCall().args, ["answer"])
            for (const task of stub.state.tasks) {
                compare(task.backend, claude)
                compare(task.pinnedModel, "claude-sonnet-4-6")
            }
            compare(named("copyTaskRadio:" + photo).checked, false)
        }

        function test_localTypesHaveNoPermissions() {
            addSavedBackend("local", "ollama")
            addSavedBackend("mlx", "omlx")
            compare(count("readFilesBox"), 0)
            compare(count("unlimitedToolsWarning"), 0)
        }

        function test_couplesPermissions() {
            const id = addSavedBackend("main", "codex")
            addSavedBackend("local", "ollama")
            compare(count("readFilesBox"), 1)
            const read = named("readFilesBox")
            const run = named("runCommandsBox")
            compare(read.checked, false)
            compare(run.checked, false)

            mouseClick(run)
            compare(lastCall().args, [id, true])
            tryCompare(named("readFilesBox"), "checked", true)
            mouseClick(named("readFilesBox"))
            compare(lastCall().args, [id, false])
            tryCompare(named("runCommandsBox"), "checked", false)
        }

        function test_validatesTheCallLimit() {
            settings.selectedCategory = "taskSettings"
            const field = named("callLimitField")
            compare(field.text, "10000")
            field.forceActiveFocus()
            field.selectAll()
            keyClick(Qt.Key_0)
            compare(lastCall().args, ["0"])
            tryCompare(named("callLimitError"), "text", "Enter a whole number from 1 to 10,000,000.")
            keyClick(Qt.Key_Backspace)
            keyClick(Qt.Key_5)
            compare(stub.state.callLimitError, "")
            compare(count("callLimitError"), 0)
        }

        function test_setsTheParallelRequests() {
            settings.selectedCategory = "backendSettings"
            const box = named("parallelRequestsBox")
            compare(box.currentText, "1")
            compare(box.count, 4)
            box.currentIndex = 3
            box.activated(3)
            compare(lastCall().name, "setParallelRequests")
            compare(lastCall().args, [4])
            tryCompare(box, "currentText", "4")
            compare(count("parallelRequestsError"), 0)
            stub.failParallelRequests = true
            box.currentIndex = 1
            box.activated(1)
            tryCompare(box, "currentText", "4")
            compare(count("parallelRequestsError"), 1)
        }

        function test_setsTheThrottle() {
            settings.selectedCategory = "backendSettings"
            const box = named("throttleModeBox")
            const field = named("throttleSecondsField")
            compare(box.currentIndex, 1)
            compare(field.text, "0")
            field.forceActiveFocus()
            field.selectAll()
            keyClick(Qt.Key_9)
            keyClick(Qt.Key_9)
            keyClick(Qt.Key_9)
            keyClick(Qt.Key_9)
            compare(lastCall().args, ["9999"])
            tryCompare(named("throttleError"), "text", "Enter a whole number of seconds from 0 to 3,600.")
            keyClick(Qt.Key_Backspace)
            compare(stub.state.throttleError, "")
            box.activated(0)
            compare(lastCall().args, ["auto"])
            tryCompare(box, "currentIndex", 0)
            compare(field.visible, false)
            box.activated(1)
            compare(lastCall().args, ["999"])
        }
    }
}
