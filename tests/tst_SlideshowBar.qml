pragma ComponentBehavior: Bound

import QtQuick
import QtTest
import "../qml"

Item {
    id: root

    width: 1000
    height: 460

    Component {
        id: barComponent

        SlideshowBar {
            width: root.width
            canStart: false
            canResume: false
            resumeSession: ""
            slideshow: ({state: "", seconds: 0})
            session: null
        }
    }

    Component {
        id: signalSpy
        SignalSpy {}
    }

    TestCase {
        id: test
        name: "SlideshowBar"
        when: windowShown

        function clickControl(control: Item): void {
            tryVerify(() => control.visible && control.enabled && control.width > 0 && control.height > 0)
            waitForPolish(root.Window.window)
            mouseClick(control)
        }

        function test_startsWithChosenIntervalWhenEligible(): void {
            const bar = createTemporaryObject(barComponent, root)
            const start = findChild(bar, "startSlideshowButton")
            const interval = findChild(bar, "slideshowInterval")
            const starts = createTemporaryObject(signalSpy, root, {target: bar, signalName: "startRequested"})
            compare(start.enabled, false)
            bar.canStart = true
            compare(interval.text, "15")
            interval.text = "0"
            compare(start.enabled, false)
            interval.text = "21"
            compare(start.enabled, true)
            clickControl(start)
            compare(starts.count, 1)
            compare(starts.signalArguments[0][0], "21")
            compare(starts.signalArguments[0][1], "")
            compare(starts.signalArguments[0][2], "10000")
            findChild(bar, "callLimitField").text = "0"
            compare(start.enabled, false)
        }

        function test_analysisCanFollowANewUpdate(): void {
            const bar = createTemporaryObject(barComponent, root, {canStart: true,
                calls: {callLimit: 350, estimate: 0, followUp: {estimate: null, webSearch: true}}})
            const start = findChild(bar, "startSlideshowButton")
            const option = findChild(bar, "analyzeWhenDoneCheckbox")
            const limit = findChild(bar, "followUpCallLimitField")
            const starts = createTemporaryObject(signalSpy, root, {target: bar, signalName: "startRequested"})
            compare(option.checked, false)
            compare(limit.visible, false)
            clickControl(start)
            compare(starts.signalArguments[0][3], "")

            clickControl(option)
            const details = findChild(bar, "followUpDetails")
            tryCompare(details, "opened", true)
            compare(limit.visible, true)
            compare(limit.text, "350")
            verify(findChild(bar, "followUpExplanation").text.includes("Stopping the slideshow starts nothing"))
            verify(findChild(bar, "followUpWebSearch").text.startsWith("Web search: On"))
            limit.text = "0"
            compare(start.enabled, false)
            const status = findChild(bar, "slideshowStatus")
            compare(status.text, "")
            details.close()
            tryCompare(details, "visible", false)
            verify(status.text.includes("follow-up call limit"))
            clickControl(findChild(bar, "followUpDetailsButton"))
            tryCompare(details, "opened", true)
            limit.text = "7"
            verify(start.x + start.width <= bar.width)
            clickControl(start)
            compare(starts.signalArguments[1][2], "350")
            compare(starts.signalArguments[1][3], "7")

            // Each new run starts with the option off.
            bar.slideshow = {state: "playing", seconds: 15}
            compare(option.visible, false)
            tryCompare(details, "visible", false)
            bar.slideshow = {state: "", seconds: 0}
            tryCompare(option, "visible", true)
            compare(option.checked, false)
            // A resumed session keeps the choice it was saved with.
            bar.canResume = true
            compare(option.visible, false)
            clickControl(findChild(bar, "resumeSlideshowButton"))
            compare(starts.signalArguments[2][3], "")
        }

        function test_followUpAddsNoRow_data(): var {
            return [{tag: "1000", width: 1000}, {tag: "900", width: 900}, {tag: "700", width: 700}]
        }

        function test_followUpAddsNoRow(data): void {
            const bar = createTemporaryObject(barComponent, root, {canStart: true, width: data.width,
                calls: {callLimit: 10000, estimate: 0, followUp: {estimate: 0, webSearch: true}}})
            const interval = findChild(bar, "slideshowInterval")
            const limit = findChild(bar, "callLimitField")
            const estimate = findChild(bar, "callEstimate")
            const option = findChild(bar, "analyzeWhenDoneCheckbox")
            const start = findChild(bar, "startSlideshowButton")
            waitForPolish(root.Window.window)
            const center = item => item.mapToItem(bar, 0, item.height / 2).y
            const right = item => item.mapToItem(bar, item.width, 0).x
            fuzzyCompare(center(interval), center(limit), 2)
            fuzzyCompare(center(option), center(estimate), 4)
            verify(right(start) <= bar.width - bar.rightPadding + 1)

            const height = bar.implicitHeight
            const left = option.mapToItem(bar, 0, 0)
            clickControl(option)
            const details = findChild(bar, "followUpDetails")
            tryCompare(details, "opened", true)
            waitForPolish(root.Window.window)
            compare(bar.implicitHeight, height)
            compare(option.mapToItem(bar, 0, 0), left)
            verify(right(findChild(bar, "followUpDetailsButton")) < limit.mapToItem(bar, 0, 0).x)
            verify(right(start) <= bar.width - bar.rightPadding + 1)

            keyClick(Qt.Key_Escape)
            tryCompare(details, "visible", false)
            compare(option.checked, true)
            compare(option.activeFocus, true)

            // A click elsewhere closes the details and keeps the focus it gave.
            clickControl(findChild(bar, "followUpDetailsButton"))
            tryCompare(details, "opened", true)
            clickControl(findChild(bar, "startSlideshowButton"))
            tryCompare(details, "visible", false)
            clickControl(findChild(bar, "followUpDetailsButton"))
            tryCompare(details, "opened", true)
            clickControl(interval)
            tryCompare(details, "visible", false)
            compare(interval.activeFocus, true)
        }

        function test_anAddedAnalysisReplacesGoToAnalyze(): void {
            const session = {id: "one", kind: "update", state: "done", calls: {waitingAnalysis: 2},
                followUp: {kind: "analyze", limit: 7, items: 0, id: null}}
            const bar = createTemporaryObject(barComponent, root, {session: session})
            const analyze = findChild(bar, "goToAnalyzeFromSlideshow")
            compare(analyze.visible, true)
            bar.session = Object.assign({}, session, {followUp: {kind: "analyze", limit: 7, items: 2, id: "one-follow-up"}})
            compare(analyze.visible, false)
        }

        function test_pauseResumeAndStopFollowPlaybackState(): void {
            const bar = createTemporaryObject(barComponent, root)
            const controls = createTemporaryObject(signalSpy, root, {target: bar, signalName: "controlRequested"})
            const pause = findChild(bar, "pauseSlideshowButton")
            const resume = findChild(bar, "resumeSlideshowButton")
            const stop = findChild(bar, "stopSlideshowButton")

            bar.slideshow = {state: "downloading", seconds: 21}
            clickControl(pause)
            tryCompare(controls, "count", 1)
            compare(controls.signalArguments[0][0], "pause")
            bar.slideshow = {state: "pausing", seconds: 21}
            compare(pause.enabled, false)
            compare(resume.visible, false)
            bar.slideshow = {state: "paused", seconds: 21}
            clickControl(resume)
            tryCompare(controls, "count", 2)
            compare(controls.signalArguments[1][0], "resume")
            clickControl(stop)
            tryCompare(controls, "count", 3)
            compare(controls.signalArguments[2][0], "stop")
        }
    }
}
