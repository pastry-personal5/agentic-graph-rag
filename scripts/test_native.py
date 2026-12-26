"""Drive the real macOS app through Peekaboo on a disposable library.

Every wait polls quickly until a deadline. A click is sent again only when
Peekaboo reports that it never reached the app. A missing prerequisite raises
RuntimeError (blocked); wrong app behavior raises AssertionError (failed)."""

import json
import os
from pathlib import Path
import plistlib
import shutil
import signal
import subprocess
import time

from test_neo4j import disposable_neo4j

ROOT = Path(__file__).resolve().parent.parent
APP = ROOT / "target/debug/agentic-graph-rag"
MAIN = "Agentic Graph RAG"
POLL = 0.1
CLICK_ATTEMPTS = 3
CAPTURE_SECONDS = 5


def peekaboo(*arguments):
    """Return Peekaboo's JSON reply. Refusals are replies too, so callers decide."""
    try:
        result = subprocess.run(["peekaboo", *map(str, arguments), "--json"], capture_output=True, text=True, timeout=30)
        return json.loads(result.stdout)
    except (subprocess.TimeoutExpired, json.JSONDecodeError) as error:
        return {"success": False, "error": {"message": str(error)}}


def preflight():
    """Raise when this Mac cannot show or observe the app right now."""
    if not shutil.which("peekaboo"):
        raise RuntimeError("Peekaboo CLI required: it is not on PATH")
    console = plistlib.loads(subprocess.check_output(["ioreg", "-n", "Root", "-d1", "-a"]))
    if console.get("IOConsoleLocked"):
        raise RuntimeError("the macOS session is locked; unlock it and rerun")
    sources = (peekaboo("permissions", "status", "--all-sources").get("data") or {}).get("sources", [])
    selected = [source for source in sources if source["isSelected"]]
    if not selected:
        raise RuntimeError("Peekaboo reported no permission source; run peekaboo permissions status --all-sources")
    missing = [item["name"] for item in selected[0]["permissions"] if item["isRequired"] and not item["isGranted"]]
    if missing:
        raise RuntimeError(f"Peekaboo ({selected[0]['displayName']}) lacks: {', '.join(missing)}")


class NativeApp:
    """One running app and its disposable library, initialized through the UI."""

    def __init__(self, directory):
        self.directory = Path(directory)
        self.process = None
        self.windows = {}  # Window IDs by title; listing windows costs more than reading one.

    def __enter__(self):
        preflight()
        # A timed-out caller sends SIGTERM; a manual script must clean up then too.
        signal.signal(signal.SIGTERM, signal.default_int_handler)
        self.log = (self.directory / "native-session.log").open("ab")
        self.library = None
        try:
            # Never test a stale binary: build where APP is, whatever CARGO_TARGET_DIR says.
            self.build(os.environ.get("CARGO", "cargo"), "build", "--quiet", "--target-dir", str(ROOT / "target"))
            shim = self.directory / "background.dylib"
            self.build("clang", "-dynamiclib", "-fobjc-arc", "-framework", "AppKit",
                       str(ROOT / "scripts/test_native_background.m"), "-o", str(shim))
            library = disposable_neo4j(self.log)
            env, root = library.__enter__()
            self.library = library
            self.env = dict(env, AGENTIC_GRAPH_RAG_LIBRARY_SETTINGS=str(root / "app"))
            self.env["DYLD_INSERT_LIBRARIES"] = str(shim)
            self.env["QT_MAC_DISABLE_FOREGROUND_APPLICATION_TRANSFORM"] = "1"
            self.env.pop("QT_QPA_PLATFORM", None)  # Offscreen windows are invisible to Peekaboo.
            self.launch()
            # The prompt opens by itself only in an active window; otherwise Continue opens it.
            offered = self.wait("the setup prompt", lambda: {"confirmLibrarySetup", "continueLibrarySetup"} & self.controls(MAIN).keys())
            if "confirmLibrarySetup" not in offered:
                self.click(MAIN, "continueLibrarySetup", lambda: "confirmLibrarySetup" in self.controls(MAIN))
            self.click(MAIN, "confirmLibrarySetup", lambda: "confirmLibrarySetup" not in self.controls(MAIN))
            self.wait_ready()
            return self
        except BaseException:
            self.close()
            raise

    def __exit__(self, *_):
        self.close()

    def close(self):
        try:
            if self.process and self.process.poll() is None:
                self.process.kill()  # Only the instance started here.
                self.process.wait(10)
        finally:
            try:
                if self.library:
                    self.library.__exit__(None, None, None)
                    self.library = None
            finally:
                self.log.close()

    def build(self, *command):
        """A broken build is a failure to fix, not a missing prerequisite."""
        result = subprocess.run(command, cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        self.note(result.stdout)
        if result.returncode:
            tail = "\n".join(result.stdout.splitlines()[-20:])
            raise AssertionError(f"{' '.join(command[:2])} failed with {result.returncode}\n{tail}")

    def note(self, text):
        self.log.write((text + "\n").encode())
        self.log.flush()

    def launch(self):
        self.windows.clear()
        self.process = subprocess.Popen([APP], cwd=ROOT, env=self.env, stdout=self.log, stderr=subprocess.STDOUT)
        # A sleeping display locks the session mid-run.
        subprocess.Popen(["caffeinate", "-d", "-w", str(self.process.pid)])
        self.window(MAIN)

    def quit(self):
        """Quit the way the user does, so the app saves its state."""
        peekaboo("app", "quit", "--pid", self.process.pid)
        try:
            code = self.process.wait(15)
        except subprocess.TimeoutExpired:
            raise AssertionError("the app did not quit within 15 seconds") from None
        assert code == 0, f"the app exited with {code}"

    def wait(self, what, check, timeout=20):
        """Poll `check` until it returns a truthy value."""
        deadline = time.monotonic() + timeout
        while True:
            if self.process.poll() is not None:
                raise AssertionError(f"the app exited with {self.process.returncode} while waiting for {what}")
            if value := check():
                return value
            if time.monotonic() > deadline:
                preflight()  # A session that locked mid-run is blocked, not failed.
                self.capture(MAIN, "native-timeout")
                names = sorted(self.observe(MAIN)[1]) if self.find_window(MAIN) else "no main window"
                self.note(f"timed out waiting for {what}; main window controls: {names}")
                raise AssertionError(f"timed out after {timeout}s waiting for {what}")
            time.sleep(POLL)

    def find_window(self, title):
        # The list is empty or an error while the app registers, and can start with
        # an untitled placeholder window, so match the exact title.
        data = peekaboo("window", "list", "--pid", self.process.pid).get("data") or {}
        return next((window for window in data.get("windows", []) if window["window_title"] == title), None)

    def window(self, title):
        return self.wait(f"window {title!r}", lambda: self.find_window(title))

    def observe(self, title):
        """Return a fresh snapshot ID and the controls keyed by QML objectName,
        or by label for native controls such as "close button"."""
        if title not in self.windows:
            self.windows[title] = self.window(title)["window_id"]
        data = peekaboo("see", "--window-id", self.windows[title], "--tree", "--no-screenshot", "--fresh").get("data") or {}
        if not data:
            del self.windows[title]  # The window may have been replaced, so list again.
        # Only identifiers are dotted paths. A label such as "photo.jpg" is kept whole.
        return data.get("snapshot_id"), {(element.get("identifier") or "").rsplit(".", 1)[-1] or element.get("label") or "": element
                                         for element in data.get("ui_elements", [])}

    def controls(self, title):
        # An empty tree is a failed read, not an empty window.
        return self.wait(f"controls in {title!r}", lambda: self.observe(title)[1])

    def click(self, title, name, until, timeout=20):
        """Click one control in the background, then wait for `until`."""
        def enabled():
            snapshot, controls = self.observe(title)
            element = controls.get(name)
            return (snapshot, element) if snapshot and element and element["is_enabled"] else None

        for attempt in range(1, CLICK_ATTEMPTS + 1):
            snapshot, element = self.wait(f"{name} to be enabled", enabled)
            reply = peekaboo("click", "--on", element["id"], "--snapshot", snapshot)
            outcome = reply.get("outcome") or {}
            self.note(f"click {name} (attempt {attempt}): {outcome.get('state')} {reply.get('error') or ''}")
            if outcome.get("mutation_dispatched") is not False:
                break  # It may have reached the app, so only observe from here.
        else:
            preflight()
            raise RuntimeError(f"Peekaboo refused to click {name} {CLICK_ATTEMPTS} times: {reply.get('error')}")
        self.wait(f"the result of clicking {name}", until, timeout)

    def wait_ready(self):
        self.wait("the library to open", lambda: self.controls(MAIN).get("open_graph", {}).get("is_enabled"), 60)

    def selected(self, title, name):
        return self.controls(title).get(name, {}).get("is_selected")

    def capture(self, title, name):
        """Save a screenshot for review. Return its path, or None if it kept
        failing, so that a failure report never hides the original error."""
        path = self.directory / f"{name}.png"
        path.unlink(missing_ok=True)
        engine = os.environ.get("AGR_NATIVE_CAPTURE_ENGINE")
        capture_options = ["--capture-engine", engine] if engine else []
        deadline = time.monotonic() + CAPTURE_SECONDS
        while self.process.poll() is None and time.monotonic() < deadline:
            if window := self.find_window(title):
                peekaboo("see", "--window-id", window["window_id"], "--no-elements", "--path", path, *capture_options)
            if path.exists():
                self.note(f"screenshot: {path}")
                return path
            time.sleep(POLL)
        self.note(f"no screenshot of {title!r}")
        return None


def screenshot(app, title, name):
    """Capture a screenshot that a suite promises to its reviewer."""
    path = app.capture(title, name)
    if not path:
        preflight()  # A session that locked mid-run is blocked, not failed.
        raise AssertionError(f"no screenshot {name}")
    return path


def setup(app):
    """First launch initialized the library, so no setup prompt remains."""
    controls = app.controls(MAIN)
    assert "confirmLibrarySetup" not in controls and "continueLibrarySetup" not in controls, "setup is still offered"
    screenshot(app, MAIN, "native-setup")


# Each destination and one control that only its page shows. Search is open at
# launch, so it comes last: its click must change the page too.
DESTINATIONS = {
    "open_browse": "browseTimeline",
    "open_graph": "graphFilters",
    "open_import": "importPhotosView",
    "open_update_library": "newUpdateView",
    "open_index": "startIndexingButton",
    "open_analyze": "startAnalysis",
    "open_review": "startReview",
    "open_status": "refreshStatusButton",
    "open_search": "searchField",
}


def navigation(app):
    app.wait("DESTINATIONS to match the sidebar",
             lambda: {name for name in app.controls(MAIN) if name.startswith("open_")} == DESTINATIONS.keys(), 5)
    images = set()
    for destination, control in DESTINATIONS.items():
        def shown():
            controls = app.controls(MAIN)
            return controls.get(destination, {}).get("is_selected") and control in controls
        app.click(MAIN, destination, shown)
        images.add(screenshot(app, MAIN, f"native-{destination}").read_bytes())
    assert len(images) == len(DESTINATIONS), "the window stopped drawing: different pages have the same screenshot"


def settings(app):
    """Settings is a separate native window that remembers its category."""
    def close():
        app.click("Settings", "close button", lambda: not app.find_window("Settings"))
        app.windows.pop("Settings")  # Reopening creates a new window ID.

    app.click(MAIN, "settingsButton", lambda: app.find_window("Settings"))
    app.click("Settings", "taskSettings", lambda: app.selected("Settings", "taskSettings"))
    screenshot(app, "Settings", "native-settings")
    # The cache is read from the open library.
    app.click("Settings", "webSettings", lambda: "webCacheLocation" in app.controls("Settings"))
    screenshot(app, "Settings", "native-settings-web")
    app.click("Settings", "shortcutSettings", lambda: "shortcutTable" in app.controls("Settings"))
    screenshot(app, "Settings", "native-shortcuts")
    app.click("Settings", "taskSettings", lambda: app.selected("Settings", "taskSettings"))
    close()
    app.click(MAIN, "settingsButton", lambda: app.find_window("Settings"))
    app.wait("Settings to reopen on the same category", lambda: app.selected("Settings", "taskSettings"), 5)
    close()


def restart(app):
    """Quit and relaunch: the library opens without setup and the layout returns."""
    def sidebar():
        # A partial tree has no button yet, which is not a width.
        return app.wait("the sidebar", lambda: app.controls(MAIN).get("settingsButton"))["bounds"]["width"]

    before = sidebar()
    app.click(MAIN, "toggleNavigationSidebar", lambda: sidebar() != before)
    # A new window opens in the default frame, so only a moved one shows that the frame returns.
    window = app.window(MAIN)
    default = window["bounds"]
    reply = peekaboo("window", "move", "--window-id", window["window_id"], "--x", default["x"] + 40, "--y", default["y"] + 40)
    app.note(f"move window: {(reply.get('outcome') or {}).get('state')} {reply.get('error') or ''}")
    app.wait("the window to move", lambda: app.window(MAIN)["bounds"] != default, 5)
    changed, bounds = sidebar(), app.window(MAIN)["bounds"]
    app.quit()
    app.launch()
    app.wait_ready()
    assert "confirmLibrarySetup" not in app.controls(MAIN), "setup is offered for an existing library"
    app.wait("the sidebar state to return", lambda: sidebar() == changed, 5)
    # macOS animates a new window to its final frame.
    app.wait(f"the window frame to return to {bounds}", lambda: app.window(MAIN)["bounds"] == bounds, 5)
    screenshot(app, MAIN, "native-restart")


CASES = {"setup": setup, "navigation": navigation, "settings": settings, "restart": restart}
