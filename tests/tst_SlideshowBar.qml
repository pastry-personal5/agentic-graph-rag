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
            waitForPolish(control.parent)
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
