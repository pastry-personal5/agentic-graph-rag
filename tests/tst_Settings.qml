import QtQuick
import QtTest

Item {
    id: host

    width: 700
    height: 450

    StubSettings { id: stub }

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
            settings.selectedCategory = 1
            named("addBackendButton").clicked()
            const id = stub.state.backends[stub.state.backends.length - 1].id
            if (type !== "codex")
                stub.setType(id, type)
            stub.setAlias(id, alias)
            return id
        }

        function test_opensAndClosesTheController() {
            compare(stub.calls[0].name, "open")
            settings.close()
            compare(lastCall().name, "close")
        }

        function test_addsAndEditsBackendRows() {
            settings.selectedCategory = 1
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

        function test_showsProfileHomeForCodexAndQwen() {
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

            stub.setType(id, "qwen_acp")
            compare(named("profileHomeField").placeholderText, "~/.qwen")
            verify(named("chooseFolderButton").visible)
            stub.setType(id, "ollama")
            compare(count("profileHomeField"), 0)
        }

        function test_assignsTasksAndAppliesOneBackendToAll() {
            const codex = addSavedBackend("main", "codex")
            const claude = addSavedBackend("claude", "claude_code")
            compare(count("taskStatus"), 7)

            stub.assign("photo_title", codex)
            stub.assign("answer", claude)
            compare(stub.state.tasks[0].type, "codex")
            verify(named("taskModelBox", 0).visible)
            compare(count("taskModelBox"), 1)
            compare(count("taskEffortBox"), 0)

            mouseClick(named("applyAllButton"))
            const dialog = named("settingsTasks").applyDialog
            tryCompare(dialog, "opened", true)
            const box = findChild(dialog.contentItem, "applyAllBox")
            box.currentIndex = 1
            dialog.applied()
            compare(lastCall().name, "applyToAll")
            compare(lastCall().args, [claude])
            tryCompare(dialog, "visible", false)
            for (const task of stub.state.tasks)
                compare(task.backend, claude)
            compare(count("taskModelBox"), 0)
        }

        function test_warnsWhenATypeDecidesItsOwnTools() {
            addSavedBackend("local", "ollama")
            compare(count("readFilesBox"), 0)
            compare(count("unlimitedToolsWarning"), 0)
            const id = addSavedBackend("qwen", "qwen_acp")
            compare(count("readFilesBox"), 1)
            verify(named("unlimitedToolsWarning").visible)
            verify(named("unlimitedToolsWarning").text.startsWith("Qwen Code ACP - Local decides"))
            stub.assign("answer", id)
            compare(count("taskModelBox"), 0)
            tryCompare(named("pinnedModel", 6), "text", "qwen3.6:35b-a3b")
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
            settings.selectedCategory = 0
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
    }
}
