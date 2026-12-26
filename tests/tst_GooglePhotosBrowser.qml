import QtQuick
import QtTest
import QtWebEngine
import "../qml"

/// Page policy fixtures. Run `python3 tests/viewer_server.py` first.
Item {
    id: host

    readonly property string pages: "http://127.0.0.1:18731"
    width: 900
    height: 600

    StubViewer { id: viewer }

    Component {
        id: browserComponent

        GooglePhotosBrowser {
            controller: viewer
            startUrl: host.pages + "/start"
            width: host.width
            height: host.height
        }
    }

    TestCase {
        id: test
        name: "GooglePhotosBrowser"
        when: windowShown
        property GooglePhotosBrowser browser: null

        function fetch(path: string): var {
            const request = new XMLHttpRequest()
            let done = false
            request.onreadystatechange = () => done = request.readyState === XMLHttpRequest.DONE
            request.open("GET", host.pages + path)
            request.send()
            tryVerify(() => done)
            return request.status === 200 ? JSON.parse(request.responseText) : null
        }

        function init(): void {
            const setup = fetch("/setup")
            if (!setup)
                skip("Start tests/viewer_server.py to run the page policy fixtures")
            viewer.profilePath = setup.root + "/profile"
            viewer.cachePath = setup.root + "/cache"
            viewer.show("no_item", {address: "one@example.com"})
            viewer.signingIn = false
            viewer.expectedDownload = ""
            viewer.downloadNavigationPending = true
            // An earlier test can leave the same event behind.
            viewer.calls = []
            browser = createTemporaryObject(browserComponent, host)
            verify(browser)
            tryVerify(() => viewer.calls.includes("succeeded " + host.pages + "/start"), 15000)
            tryVerify(() => viewer.calls.includes("playback true"))
            viewer.calls = []
        }

        function js(code: string): var {
            let done = false
            let value
            browser.page.runJavaScript(code, WebEngineScript.MainWorld, result => { value = result; done = true })
            tryVerify(() => done)
            return value
        }

        /// Runs code from a real click, so the page has user activation.
        function click(code: string): void {
            js("document.getElementById('b').onclick = () => { " + code + " }; 1")
            mouseClick(browser.page, 200, 30)
        }

        function test_slideshowCounterFollowsTheActiveRun() {
            browser.updateSession = {id: "old", updateProgress: {processed: 33}};
            const status = findChild(browser, "slideshowStatus");
            verify(status);
            browser.slideshow = {state: "describing", seconds: 15,
                session: {id: "live", updateProgress: {processed: 2}}};
            tryCompare(status, "text", "Writing title and description… · 15 seconds · 2 visited");
            browser.updateSession = {id: "another", updateProgress: {processed: 77}};
            browser.slideshow = {state: "paused", seconds: 15,
                session: {id: "live", updateProgress: {processed: 2}}};
            tryCompare(status, "text", "Paused · 15 seconds · 2 visited");
            browser.slideshow = {state: "downloading", seconds: 15,
                session: {id: "live", updateProgress: {processed: 3}}};
            tryCompare(status, "text", "Downloading photo… · 15 seconds · 3 visited");
        }

        function test_keepsDrawingOnlyWhileAnUpdateRuns(): void {
            const drawing = () => viewer.calls.filter(call => call.startsWith("draw "))
            const play = state => browser.slideshow = {state: state, seconds: 15}
            compare(drawing(), [])
            // One request covers every step. Pausing and stopping still settle the page.
            for (const state of ["playing", "downloading", "saving", "describing", "pausing"])
                play(state)
            compare(drawing(), ["draw window"])
            play("paused")
            compare(drawing(), ["draw window", "draw none"])
            play("playing")
            play("stopping")
            compare(drawing().length, 3)
            play("")
            compare(drawing().pop(), "draw none")
            play("playing")
            browser.visible = false
            compare(drawing().pop(), "draw none")
            browser.visible = true
            compare(drawing().pop(), "draw window")
            viewer.calls = []
            browser.destroy()
            tryVerify(() => drawing().length === 1)
            compare(drawing(), ["draw none"])
        }

        function test_keepsThePageWhenALinkOrRedirectIsBlocked_data(): var {
            return [{tag: "link", to: "http://127.0.0.1:18732/link", shown: "127.0.0.1:18732"},
                {tag: "redirect", to: "/redirect", shown: "127.0.0.1:18732"},
                {tag: "host that Qt cannot parse", to: "http://-a.localhost:18732/link", shown: "an unsupported address"},
                {tag: "file", to: "file:///etc/hosts", shown: null}]
        }

        function test_keepsThePageWhenALinkOrRedirectIsBlocked(row: var): void {
            click("location.href = '" + row.to + "'")
            if (row.shown) {
                tryCompare(browser, "blockedHost", row.shown)
                tryVerify(() => viewer.calls.includes("stopped"))
                verify(findChild(browser, "googlePhotosSite").text.includes(row.shown))
            } else {
                wait(300)
            }
            compare(String(browser.page.url), host.pages + "/start")
            compare(js("document.body.innerText.includes('fixture')"), true)
            verify(!fetch("/hits").some(hit => hit.startsWith("18732")))
        }

        function test_opensPhotosWhenSignInEndsOnTheAccountPage(): void {
            click("location.href = '/allowed'")
            tryVerify(() => viewer.calls.includes("succeeded " + host.pages + "/allowed"))
            viewer.signingIn = true
            click("location.href = '/account-finish'")
            tryVerify(() => viewer.calls.includes("succeeded " + host.pages + "/account-finish"))
            tryVerify(() => viewer.calls.includes("succeeded " + host.pages + "/start"))
            compare(browser.blockedHost, "")
            verify(!fetch("/hits").some(hit => hit.startsWith("18732")))
        }

        function test_reportsRouteChangesInsideAPage(): void {
            js("history.pushState({}, '', '/photo/A'); 1")
            tryVerify(() => viewer.calls.includes("route " + host.pages + "/photo/A"))
            verify(!viewer.calls.includes("started"))
        }

        function test_rejectsAnUntrustedCertificate(): void {
            click("location.href = 'https://localhost:18733/secure'")
            tryVerify(() => viewer.calls.includes("lost"))
            verify(!fetch("/hits").some(hit => hit.startsWith("18733")))
        }

        function test_popupsOpenNoWindow(): void {
            js("window.open('/script-popup'); 1")
            click("window.open('http://127.0.0.1:18732/popup')")
            wait(500)
            compare(String(browser.page.url), host.pages + "/start")
            verify(!fetch("/hits").some(hit => hit.includes("popup")))
            click("window.open('/allowed')")
            tryVerify(() => viewer.calls.includes("succeeded " + host.pages + "/allowed"))
        }

        function test_downloadsAreCanceled(): void {
            let seen = null
            const record = download => seen = download
            browser.profile.downloadRequested.connect(record)
            click("location.href = '/download'")
            tryVerify(() => seen !== null)
            tryVerify(() => seen.state === WebEngineDownloadRequest.DownloadCancelled)
            browser.profile.downloadRequested.disconnect(record)
            compare(String(browser.page.url), host.pages + "/start")
        }

        function test_attachmentNavigationKeepsTheVerifiedDocument(): void {
            viewer.expectedDownload = host.pages + "/download"
            let seen = null
            browser.profile.downloadRequested.connect(download => seen = download)
            click("location.href = '/download'")
            tryVerify(() => seen !== null)
            tryCompare(browser, "pendingDownloadNavigation", "")
            compare(String(browser.page.url), host.pages + "/start")
            verify(!viewer.calls.includes("started"))
            verify(!viewer.calls.includes("stopped"))

            viewer.expectedDownload = host.pages + "/allowed"
            click("location.href = '/allowed'")
            tryVerify(() => viewer.calls.includes("succeeded " + host.pages + "/allowed"))
            verify(viewer.calls.includes("started"))
        }

        function test_statusTargetRequiresMatchingAccount(): void {
            browser.targetAccount = "b"
            browser.targetAddress = "two@example.com"
            viewer.show("verified", {account: "a", address: "one@example.com", kind: "photo", imported: true})
            tryCompare(browser, "canStart", false)
            verify(findChild(browser, "googlePhotosStatus").text.includes("two@example.com"))
            viewer.show("verified", {account: "b", address: "two@example.com", kind: "photo", imported: true})
            tryCompare(browser, "canStart", true)
        }

        function test_abandonedAttachmentRequiresReloadBeforePlayback(): void {
            viewer.show("verified", {address: "one@example.com", kind: "photo", imported: true})
            tryCompare(browser, "canStart", true)

            // Inject the state established by LoadStarted without delivering a terminal event.
            browser.pendingDownloadNavigation = host.pages + "/download"
            tryCompare(browser, "canStart", false)
            viewer.downloadNavigationPending = false
            tryCompare(browser, "downloadNavigationNeedsReload", true)
            tryCompare(browser, "pendingDownloadNavigation", "")
            compare(browser.canStart, false)
            browser.slideshow = {state: "paused", seconds: 15}
            const resume = findChild(browser, "resumeSlideshowButton")
            verify(!!resume, "Object exists")
            tryCompare(resume, "enabled", false)

            click("location.href = 'https://localhost:18733/secure'")
            tryVerify(() => viewer.calls.includes("lost"))
            compare(browser.downloadNavigationNeedsReload, true)
            compare(browser.canStart, false)
            compare(resume.enabled, false)

            browser.page.url = host.pages + "/start"
            tryVerify(() => viewer.calls.includes("succeeded " + host.pages + "/start"))
            tryCompare(browser, "canStart", true)
            tryCompare(resume, "enabled", true)
        }

        function test_unsettledNextRequiresFreshDocument(): void {
            viewer.show("verified", {address: "one@example.com", kind: "photo", imported: true,
                        playbackNavigation: "pending"})
            tryCompare(browser, "canStart", false)
            browser.slideshow = {state: "paused", seconds: 15}
            const resume = findChild(browser, "resumeSlideshowButton")
            verify(!!resume, "Object exists")
            tryCompare(resume, "enabled", false)
            viewer.show("verified", {address: "one@example.com", kind: "photo", imported: true,
                        playbackNavigation: "reload"})
            tryCompare(browser, "canStart", false)
            const reload = findChild(browser, "reloadGooglePhotosButton")
            verify(!!reload, "Object exists")
            mouseClick(reload)
            tryVerify(() => viewer.calls.includes("succeeded " + host.pages + "/start"))
            tryCompare(browser, "canStart", true)
            tryCompare(resume, "enabled", true)
        }

        function test_storedDownloadMatchesTheMenuLabelWithItsShortcut(): void {
            const playback = fetch("/playback-script").script
            js(`
                history.pushState({}, "", "/photo/fixture");
                document.body.innerHTML = \`
                    <div class="fzyONc" data-media-key="fixture">
                        <div class="VmkiKe" style="text-align: center">
                            <c-wiz data-media-key="fixture" data-width="1" data-height="1">
                                <img class="BiCYpc" src="data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7">
                            </c-wiz>
                        </div>
                        <div role="menu" hidden>
                            <div role="menuitem" aria-label="Download (keyboard shortcut Shift+D)">
                                <span>Download</span><span>Shift+D</span>
                            </div>
                            <div role="menuitem">Download all</div>
                        </div>
                    </div>\`;
                document.querySelectorAll('[role="menuitem"]').forEach(entry =>
                    entry.addEventListener("click", () => document.body.dataset.clicked = entry.textContent.trim()));
                true;
            `)
            tryVerify(() => js("document.querySelector('img').naturalWidth === 1"))
            const command = phase => JSON.parse(js(`(${playback})({
                phase: "${phase}",
                probe: () => JSON.stringify({item: "fixture", address: "one@example.com", kind: "photo"})
            })`)).state
            compare(command("find_download"), "waiting")
            js("document.querySelector('[role=menu]').hidden = false")
            compare(command("find_download"), "download_ready")
            compare(js("document.body.dataset.clicked ?? ''"), "")
            compare(command("download"), "sent")
            compare(js("document.body.dataset.clicked"), "DownloadShift+D")
        }

        function test_readsInfoWhileTheOpenButtonStaysVisible(): void {
            const playback = fetch("/playback-script")
            js(`
                history.pushState({}, "", "/photo/fixture");
                document.body.innerHTML = \`
                    <div class="fzyONc" data-media-key="fixture">
                        <c-wiz data-media-key="fixture" data-width="640" data-height="480">Photo</c-wiz>
                        <button aria-label="Open info">Open info</button>
                        <aside data-p='["fixture"]' hidden>
                            <h1>Info</h1>
                            <button aria-label="Close info">Close info</button>
                            <div>Dec 12, 2024</div>
                            <div>Thu, 3:15 pm</div>
                            <div>GMT+9:00</div>
                            <h2>Details</h2>
                            <div>fixture.jpg</div>
                        </aside>
                    </div>\`;
                const panel = document.querySelector("aside");
                document.querySelector('[aria-label="Open info"]').onclick = () => panel.hidden = false;
                document.querySelector('[aria-label="Close info"]').onclick = () => panel.hidden = true;
                true;
            `)
            const command = phase => JSON.parse(js(`(${playback.script})({
                phase: "${phase}",
                probe: () => JSON.stringify({item: "fixture", address: "one@example.com", kind: "photo"}),
                readInfo: (${playback.details})
            })`))
            compare(command("read_info").state, "waiting")
            const info = command("read_info")
            compare(info.state, "info")
            compare(info.filename, "fixture.jpg")
            compare(info.time, "2024:12:12 15:15:00")
            compare(info.offset, "+09:00")

            js(`document.querySelector("aside").insertAdjacentHTML("beforeend",
                "<div>Jan 1, 2020</div><div>Wed, 9:00 am</div><div>UTC</div>"); 1`)
            const ambiguous = command("read_info")
            compare(ambiguous.filename, "fixture.jpg")
            compare(ambiguous.time, undefined)
            compare(ambiguous.offset, undefined)

            compare(command("close_info").state, "waiting")
            compare(command("close_info").state, "info_closed")
            compare(js('document.querySelector("aside").hidden'), true)
        }

        function test_devicePermissionsAreDenied(): void {
            js("window.out = {}; Notification.requestPermission().then(r => out.notify = r);"
                + "navigator.geolocation.getCurrentPosition(() => out.place = 'granted', e => out.place = e.code);"
                + "navigator.mediaDevices.getUserMedia({video: true}).then(() => out.camera = 'granted', e => out.camera = e.name); 1")
            click("navigator.mediaDevices.getDisplayMedia().then(() => out.screen = 'granted', e => out.screen = e.name);"
                + "document.documentElement.requestFullscreen().then(() => out.full = 'granted', e => out.full = 'denied')")
            tryVerify(() => js("Object.keys(out).length") >= 4, 10000)
            const out = JSON.parse(js("JSON.stringify(out)"))
            verify(!Object.values(out).includes("granted"), JSON.stringify(out))
            compare(out.place, 1)
            compare(browser.page.isFullScreen, false)
        }

        function test_reloadRecoversALostPage(): void {
            compare(fetch("/end-page/" + browser.page.renderProcessPid), true)
            tryVerify(() => viewer.calls.includes("lost"))
            wait(500)
            verify(!viewer.calls.includes("started"), "Nothing reloads without the owner")
            mouseClick(findChild(browser, "reloadGooglePhotosButton"))
            tryVerify(() => viewer.calls.includes("succeeded " + host.pages + "/start"))
        }

        function test_editCommandsReachThePage(): void {
            browser.focusPage()
            tryCompare(browser, "pageHasFocus", true)
            js("document.getElementById('i').focus(); 1")
            browser.edit("selectAll")
            tryVerify(() => js("String(getSelection())") === "text")
            js("document.execCommand('insertText', false, 'new'); 1")
            browser.edit("undo")
            tryVerify(() => js("document.getElementById('i').value") === "text")
        }

        function test_hidingMutesAndKeepsThePage(): void {
            compare(browser.page.audioMuted, false)
            browser.visible = false
            compare(browser.page.audioMuted, true)
            verify(viewer.calls.includes("update stop"))
            verify(viewer.calls.includes("playback false"))
            compare(js("document.title"), "fixture")
            browser.visible = true
            compare(browser.page.audioMuted, false)
            verify(!viewer.calls.includes("started"))
        }

        function test_statesNameTheNextStep(): void {
            const status = findChild(browser, "googlePhotosStatus")
            viewer.show("verified", {address: "<b>one</b>", kind: "video"})
            compare(status.text, "<b>one</b> · Video open")
            compare(status.textFormat, Text.PlainText)
            viewer.show("account_not_in_library", {address: "two@gmail.com"})
            verify(status.text.startsWith("two has no imported items"))
            browser.upgradeRequired = true
            compare(status.text, "Upgrade the local library in Import to look for two.")
        }
    }
}
