import QtQuick
import QtTest
import Phenix.Style as UI

Item {
    width: 360
    height: 100

    UI.MarqueeLabel {
        id: title
        width: 116
        text: "A long song title that cannot possibly fit in this space"
        autoplay: true
    }

    TestCase {
        name: "SharedMarqueeMotion"
        when: windowShown
        function cleanup() {
            UI.PhenixConfig.motion.reducedMotion = false
            UI.PhenixConfig.motion.durationScale = 1
            UI.PhenixConfig.motion.marquee = ({})
        }
        function test_disableWhileMoving() {
            tryVerify(() => title.offset > 0, 2500)
            UI.PhenixConfig.motion.reducedMotion = true
            verify(!title.scrolling)
            compare(title.offset, 0)
            compare(title.labelItem.elide, Text.ElideRight)
            verify(title.text.includes("song title"))

            UI.PhenixConfig.motion.reducedMotion = false
            tryVerify(() => title.offset > 0, 2500)
            UI.PhenixConfig.motion.durationScale = 0
            verify(!title.scrolling)
            compare(title.offset, 0)
        }

        function test_defaultsAndInvalidOverrides() {
            compare(title.startPauseMs, 900)
            compare(title.endPauseMs, 1000)
            compare(title.palette.marqueeTravelDuration(48), 1000)
            title.palette.marquee = ({startPauseMs: -1, endPauseMs: 2147483648, pixelsPerSecond: 0})
            compare(title.startPauseMs, 900)
            compare(title.endPauseMs, 1000)
            compare(title.palette.marqueeTravelDuration(48), 1000)
        }

        function test_configuredPhasesAndSpeed() {
            title.palette.marquee = ({startPauseMs: 240, endPauseMs: 600, pixelsPerSecond: title.travel * 4})
            compare(title.startPauseMs, 240)
            compare(title.endPauseMs, 600)
            compare(title.travelDuration, 250)
            wait(120)
            compare(title.offset, 0)
            tryVerify(() => title.offset > 0, 1000)
            tryVerify(() => title.offset === title.travel, 1200)
            wait(330)
            compare(title.offset, title.travel)
            tryCompare(title, "offset", 0, 1100)
        }

        function test_liveOverrideAndZeroPause() {
            title.palette.marquee = ({startPauseMs: 0, endPauseMs: 0, pixelsPerSecond: title.travel * 2})
            compare(title.startPauseMs, 0)
            compare(title.endPauseMs, 0)
            compare(title.travelDuration, 500)
            tryVerify(() => title.offset > 0, 600)
            title.palette.marquee = ({startPauseMs: 550, endPauseMs: 1200, pixelsPerSecond: title.travel})
            compare(title.offset, 0)
            compare(title.travelDuration, 1000)
            wait(160)
            compare(title.offset, 0)
        }

        function test_defaultPolicyKeepsExplicitLocalPause() {
            title.motionEnabled = false
            verify(!title.scrolling)
            compare(title.offset, 0)
            title.motionEnabled = true
            verify(title.scrolling)
        }
    }
}
