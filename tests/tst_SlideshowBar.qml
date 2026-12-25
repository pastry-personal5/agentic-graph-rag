pragma ComponentBehavior: Bound

import QtQuick
import QtTest
import "../qml"

Item {
    id: root

    width: 900
    height: 120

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
            tryCompare(limit, "visible", true)
            compare(limit.text, "350")
            verify(findChild(bar, "followUpExplanation").text.includes("Stopping the slideshow starts nothing"))
            verify(findChild(bar, "followUpWebSearch").text.startsWith("Web search: On"))
            limit.text = "0"
            compare(start.enabled, false)
            limit.text = "7"
            verify(start.x + start.width <= bar.width)
            clickControl(start)
            compare(starts.signalArguments[1][2], "350")
            compare(starts.signalArguments[1][3], "7")

            // Each new run starts with the option off.
            bar.slideshow = {state: "playing", seconds: 15}
            compare(option.visible, false)
            bar.slideshow = {state: "", seconds: 0}
            tryCompare(option, "visible", true)
            compare(option.checked, false)
            // A resumed session keeps the choice it was saved with.
            bar.canResume = true
            compare(option.visible, false)
            clickControl(findChild(bar, "resumeSlideshowButton"))
            compare(starts.signalArguments[2][3], "")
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
