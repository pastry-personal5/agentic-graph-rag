import QtQuick

/// Stands in for SettingsController. It records calls and applies the
/// controller's simple rules so the view responds.
QtObject {
    id: root

    property var calls: []
    property var state: fresh()
    property string view: JSON.stringify(state)
    property int nextId: 1
    property var usage: null

    property var webServices: ({key: true, tavily: "", wikipedia: ""})
    function webSearchServices(): string { return JSON.stringify(webServices) }
    property bool failWebSearch: false
    function setWebSearch(on: bool): bool {
        call("setWebSearch", [on])
        if (!failWebSearch)
            update(next => next.webSearch = on)
        return !failWebSearch
    }
    function testWebSearch(): void {
        call("testWebSearch", [])
        webServices = {key: webServices.key, tavily: webServices.key ? "testing" : "no_key", wikipedia: "testing"}
    }

    property var cache: ({state: "ready", saved: {location: "/data/databases/neo4j", searches: 0, held: 0, bytes: 0}})
    function webCache(): string { return JSON.stringify(cache) }
    function readWebCache(): void { call("readWebCache", []) }
    function clearWebCache(): void {
        call("clearWebCache", [])
        cache = {state: "clearing", saved: cache.saved, cleared: 0}
    }

    /// Bindings by action. The core crate owns and tests the real rules.
    property var bindings: ({})
    property bool failShortcuts: false
    readonly property var factory: ({open_settings: ["Ctrl+,"], find_photos: ["Ctrl+F"]})
    readonly property string shortcuts: {
        const keys = {}
        const names = {open_settings: "Open Settings", open_browse: "Open Browse", open_search: "Open Search", find_photos: "Find photos",
            review_items: "Review items", undo_transfer: "Undo"}
        const actions = Object.keys(names).map(id => {
            const current = bindings[id] ?? factory[id] ?? []
            for (const binding of current)
                keys[binding] = [...keys[binding] ?? [], id]
            return {id: id, name: names[id], context: id === "undo_transfer" ? "Decided moves" : "",
                explanation: ("Explains " + names[id] + ". ").repeat(id === "open_browse" ? 20 : 1), factory: factory[id] ?? [], custom: id in bindings,
                current: current.map(entry => Object.assign(shown(entry), {problem: null}))}
        })
        return JSON.stringify({actions: actions, keys: keys})
    }

    function shown(binding: string): var { return {binding: binding, text: binding, spoken: binding} }
    function shortcutTexts(list: string): string { return JSON.stringify(JSON.parse(list).map(shown)) }
    function shortcutBinding(key: int, modifiers: int): string {
        if (key >= Qt.Key_Shift && key <= Qt.Key_ScrollLock)
            return ""
        return (modifiers & Qt.ControlModifier ? "Ctrl+" : "") + String.fromCharCode(key)
    }
    function checkShortcuts(action: string, list: string): string {
        const used = JSON.parse(list).find(binding => JSON.parse(shortcuts).keys[binding]?.some(id => id !== action))
        return used ? JSON.stringify({code: "used", text: used, other: {name: "Find photos", context: ""}}) : ""
    }
    function setShortcuts(action: string, list: string): string {
        calls = [...calls, {name: "setShortcuts", args: [action, list]}]
        const problem = failShortcuts ? JSON.stringify({code: "failed"}) : list ? checkShortcuts(action, list) : ""
        if (problem)
            return problem
        const next = Object.assign({}, bindings)
        if (list)
            next[action] = JSON.parse(list)
        else
            delete next[action]
        bindings = next
        return ""
    }

    function geoapifyUsage(): string { return JSON.stringify(usage) }
    function setLookUpCapturePlaces(enabled: bool): bool {
        calls = [...calls, {name: "setLookUpCapturePlaces", args: [enabled]}]
        state.lookUpCapturePlaces = enabled
        publish()
        return true
    }

    property bool failOriginalPhotos: false
    function setShowOriginalPhotos(enabled: bool): bool {
        calls = [...calls, {name: "setShowOriginalPhotos", args: [enabled]}]
        if (!failOriginalPhotos)
            state.showOriginalPhotos = enabled
        publish()
        return !failOriginalPhotos
    }

    function fresh(): var {
        const tasks = ["photo_description", "video_description",
            "build_triples", "review_triples", "place_concepts", "answer"].map(id => ({
                id: id, backend: null, type: null, model: null, effort: null, pinnedModel: null,
                copyReady: false, efforts: [], status: "waiting", reason: "choose_backend"
            }))
        // Mirrors Kind::spec in the core crate.
        const types = [
            {value: "codex", label: "Codex App Server - Remote", homeHint: "~/.codex", grants: "optional"},
            {value: "claude_code", label: "Claude Code print mode - Remote", homeHint: null, grants: "optional"},
            {value: "ollama", label: "Ollama native chat - Local", homeHint: null, grants: "none",
                defaultHost: "127.0.0.1", defaultPort: "8186"},
            {value: "omlx", label: "oMLX Chat Completions - Local", homeHint: null, grants: "none",
                defaultHost: "127.0.0.1", defaultPort: "8196"}
        ]
        return {file: "", callLimit: "10000", callLimitError: "", throttle: "0", throttleError: "", parallelRequests: 1, parallelRequestsFailed: false, lookUpCapturePlaces: true, showOriginalPhotos: true,
            webSearch: false, webSearchBlocked: "",
            types: types, backends: [], tasks: tasks}
    }

    function reset(): void {
        calls = []
        nextId = 1
        state = fresh()
        usage = null
        failWebSearch = false
        webServices = {key: true, tavily: "", wikipedia: ""}
        cache = {state: "ready", saved: {location: "/data/databases/neo4j", searches: 0, held: 0, bytes: 0}}
        bindings = {}
        failShortcuts = false
        publish()
    }

    function publish(): void {
        state.catalog = state.backends.filter(row => row.saved).map(row => ({
            id: row.id, alias: row.savedAlias, type: row.type, pinnedModel: row.type === "claude_code" ? "claude-sonnet-4-6" : null,
            models: row.models ?? [], listing: row.listing ?? ""
        }))
        for (const task of state.tasks) {
            const backend = state.catalog.find(row => row.id === task.backend)
            const descriptor = backend?.models.find(row => row.id === task.model)
            task.copyReady = !!(backend?.pinnedModel || descriptor && !backend.listing)
            task.efforts = descriptor?.efforts ?? []
        }
        view = JSON.stringify(state)
    }

    /// Changes a copy of the state and stores it back.
    function update(change: var): void {
        const next = state
        change(next)
        state = next
        publish()
    }

    function call(name: string, args: var): void {
        calls = calls.concat([{name: name, args: args}])
    }

    function find(next: var, id: string): var { return next.backends.find(row => row.id === id) }

    function point(row: var, backend: var): void {
        row.backend = backend.id
        row.type = backend.type
        row.pinnedModel = {claude_code: "claude-sonnet-4-6"}[backend.type] ?? null
        row.model = row.effort = null
        row.status = "waiting"
        row.reason = row.pinnedModel ? "observation_failed" : "choose_model"
    }

    function open(): void { call("open", []) }
    function close(): void { call("close", []) }

    function addBackend(): string {
        const id = "b" + nextId++
        call("addBackend", [])
        update(next => next.backends.push({id: id, alias: "", type: "codex", profileHome: "",
            host: "", port: "", think: false, aliasError: "", homeError: "", saved: false, savedAlias: null, readFiles: false,
            runCommands: false, listing: "", test: ""}))
        return id
    }

    function setType(id: string, type: string): void {
        call("setType", [id, type])
        update(next => {
            const row = find(next, id)
            row.type = type
            row.profileHome = ""
            row.host = type === "ollama" || type === "omlx" ? "127.0.0.1" : ""
            row.port = {ollama: "8186", omlx: "8196"}[type] ?? ""
            row.think = false
            row.readFiles = row.runCommands = false
        })
    }

    function setAlias(id: string, alias: string): void {
        call("setAlias", [id, alias])
        update(next => {
            const row = find(next, id)
            row.alias = alias
            row.aliasError = alias === "" ? "alias_empty" : /^[A-Za-z0-9_-]+$/.test(alias) ? "" : "alias_characters"
            if (row.aliasError === "") {
                row.saved = true
                row.savedAlias = alias
            }
        })
    }

    function setProfileHome(id: string, path: string): void {
        call("setProfileHome", [id, path])
        update(next => {
            const row = find(next, id)
            row.profileHome = path
            row.homeError = path.startsWith("/") ? "" : "home_relative"
        })
    }

    /// Accepts only 127.0.0.1 or localhost, a simpler rule than the core's.
    function setOllama(id: string, host: string, port: string, think: bool): string {
        call("setOllama", [id, host, port, think])
        const error = host === "" ? "host_empty"
            : host !== "127.0.0.1" && host !== "localhost" ? "host_not_local"
            : !/^[0-9]+$/.test(port) || Number(port) < 1 || Number(port) > 65535 ? "port_invalid" : ""
        if (error === "")
            update(next => Object.assign(find(next, id), {host: host, port: port, think: think}))
        return error
    }

    /// Accepts only 127.0.0.1, a simpler rule than the core's.
    function setOmlx(id: string, host: string, port: string, think: bool): string {
        call("setOmlx", [id, host, port, think])
        const error = host === "" ? "host_empty"
            : host === "localhost" ? "host_not_ip"
            : host !== "127.0.0.1" ? "host_not_local"
            : !/^[0-9]+$/.test(port) || Number(port) < 1 || Number(port) > 65535 ? "port_invalid" : ""
        if (error === "")
            update(next => Object.assign(find(next, id), {host: host, port: port, think: think}))
        return error
    }

    function removeBackend(id: string): void {
        call("removeBackend", [id])
        update(next => next.backends = next.backends.filter(row => row.id !== id))
    }

    function testBackend(id: string): void { call("testBackend", [id]) }

    function assign(task: string, id: string): void {
        call("assign", [task, id])
        update(next => {
            const row = next.tasks.find(entry => entry.id === task)
            if (row.backend !== id)
                point(row, find(next, id))
        })
    }

    function choosePair(row: var, backend: var, model: string): void {
        if (row.backend !== backend.id)
            point(row, backend)
        if (row.pinnedModel || row.model === model)
            return
        const descriptor = backend.models.find(entry => entry.id === model)
        row.model = model
        if (!descriptor.efforts.includes(row.effort))
            row.effort = descriptor.defaultEffort
        row.status = "supported"
        row.reason = ""
    }

    function selectModel(task: string, id: string, model: string): void {
        call("selectModel", [task, id, model])
        update(next => choosePair(next.tasks.find(row => row.id === task), find(next, id), model))
    }

    function copyTaskAssignment(task: string): void {
        call("copyTaskAssignment", [task])
        update(next => {
            const source = next.tasks.find(row => row.id === task)
            for (const row of next.tasks) {
                if (row.id !== task)
                    choosePair(row, find(next, source.backend), source.pinnedModel ?? source.model)
            }
        })
    }

    function setEffort(task: string, effort: string): void {
        call("setEffort", [task, effort])
        update(next => next.tasks.find(row => row.id === task).effort = effort)
    }

    function setReadFiles(id: string, on: bool): void {
        call("setReadFiles", [id, on])
        update(next => {
            const row = find(next, id)
            row.readFiles = on
            row.runCommands = row.runCommands && on
        })
    }

    function setRunCommands(id: string, on: bool): void {
        call("setRunCommands", [id, on])
        update(next => {
            const row = find(next, id)
            row.runCommands = on
            row.readFiles = row.readFiles || on
        })
    }

    function setCallLimit(text: string): void {
        call("setCallLimit", [text])
        update(next => {
            next.callLimit = text
            next.callLimitError = /^[0-9]+$/.test(text) && Number(text) >= 1 && Number(text) <= 10000000 ? "" : "call_limit"
        })
    }

    property bool failParallelRequests: false
    function setParallelRequests(count: int): void {
        call("setParallelRequests", [count])
        update(next => {
            next.parallelRequestsFailed = failParallelRequests
            if (!failParallelRequests)
                next.parallelRequests = count
        })
    }

    function setThrottle(text: string): void {
        call("setThrottle", [text])
        update(next => {
            next.throttle = text
            next.throttleError = text === "auto" || /^[0-9]+$/.test(text) && Number(text) <= 3600 ? "" : "throttle"
        })
    }
}
