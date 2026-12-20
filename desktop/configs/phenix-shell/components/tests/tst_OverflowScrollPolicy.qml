import QtQuick
import QtQuick.Controls.Basic
import QtTest
import ".." as Shell
import "../ScrollVelocity.js" as Velocity

Item {
    id: scene
    width: 320
    height: 240

    TestCase {
        name: "OverflowScrollPolicy"
        when: windowShown

        Component {
            id: flickableFixture
            Flickable {
                id: flick
                width: 200
                height: 120
                contentWidth: width
                contentHeight: height
                clip: true
                // Fix test physics, not production's platform-specific defaults.
                flickDeceleration: 1600
                maximumFlickVelocity: 2500
                property alias scrollingAllowed: policy.scrollingAllowed
                property alias direction: policy.direction

                Shell.OverflowScrollPolicy {
                    id: policy
                    viewport: flick
                }
            }
        }

        Component {
            id: scrollViewFixture
            ScrollView {
                id: scrollView
                width: 200
                height: 120
                contentWidth: availableWidth
                contentHeight: naturalHeight
                property real naturalHeight: 80
                ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
                ScrollBar.vertical.policy: policy.canScroll ? ScrollBar.AsNeeded : ScrollBar.AlwaysOff

                readonly property Shell.OverflowScrollPolicy policy: Shell.OverflowScrollPolicy {
                    viewport: scrollView.contentItem as Flickable
                }

                Item {
                    implicitWidth: scrollView.availableWidth
                    implicitHeight: scrollView.naturalHeight
                }
            }
        }

        Component {
            id: momentumFixture

            Flickable {
                id: flick
                width: 200
                height: 120
                contentWidth: width
                contentHeight: 4000
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                flickDeceleration: 1600
                maximumFlickVelocity: 2500
                property alias momentum: momentum

                Shell.TouchpadMomentum {
                    id: momentum
                    viewport: flick
                    enabled: true
                }
            }
        }

        function feedFastGesture(view, time) {
            const m = view.momentum
            const initial = view.contentY
            m.observeWheel(Qt.ScrollBegin, 0, 0, 0, 0, time)
            m.observeWheel(Qt.ScrollUpdate, 0, -20, 0, -20, time + 10)
            m.recordPosition(initial + 20, time + 10)
            m.observeWheel(Qt.ScrollUpdate, 0, -25, 0, -25, time + 30)
            m.recordPosition(initial + 45, time + 30)
            m.observeWheel(Qt.ScrollUpdate, 0, -25, 0, -25, time + 50)
            m.recordPosition(initial + 70, time + 50)
        }

        function test_fitThresholdAndWheel() {
            const view = createTemporaryObject(flickableFixture, scene, { contentHeight: 80 })
            verify(view !== null)
            tryCompare(view, "interactive", false)
            compare(view.boundsBehavior, Flickable.StopAtBounds)
            mouseWheel(view, 60, 60, 0, -120, Qt.NoButton)
            wait(150)
            compare(view.contentY, view.originY)

            view.contentHeight = view.height
            tryCompare(view, "interactive", false)
            view.contentHeight = view.height + 1
            tryCompare(view, "interactive", true)
            view.contentHeight = 1200
            mouseWheel(view, 60, 60, 0, -120, Qt.NoButton)
            tryVerify(() => view.contentY > view.originY)
            view.height = 1200
            tryCompare(view, "interactive", false)
            tryCompare(view, "contentY", view.originY)
            tryCompare(view, "moving", false)
            view.height = 120
            tryCompare(view, "interactive", true)
        }

        function test_scrollViewContentItem() {
            const scroll = createTemporaryObject(scrollViewFixture, scene)
            verify(scroll !== null)
            const view = scroll.contentItem
            tryCompare(view, "interactive", false)
            compare(scroll.ScrollBar.vertical.policy, ScrollBar.AlwaysOff)
            scroll.naturalHeight = 900
            tryCompare(view, "interactive", true)
            compare(scroll.ScrollBar.vertical.policy, ScrollBar.AsNeeded)
            mouseWheel(view, 60, 60, 0, -120, Qt.NoButton)
            tryVerify(() => view.contentY > view.originY)
            scroll.naturalHeight = 80
            tryCompare(view, "interactive", false)
            tryCompare(view, "contentY", view.originY)
            compare(scroll.ScrollBar.vertical.policy, ScrollBar.AlwaysOff)
        }

        function test_horizontalOverflow() {
            const view = createTemporaryObject(flickableFixture, scene, {
                direction: Flickable.HorizontalFlick,
                contentWidth: 120
            })
            verify(view !== null)
            tryCompare(view, "interactive", false)
            view.contentWidth = 1000
            tryCompare(view, "interactive", true)
            mouseWheel(view, 60, 60, -120, 0, Qt.NoButton)
            tryVerify(() => view.contentX > view.originX)
            view.contentWidth = view.width
            tryCompare(view, "interactive", false)
            tryCompare(view, "contentX", view.originX)
        }

        function test_nativeMomentumIsVelocityDependent() {
            const view = createTemporaryObject(flickableFixture, scene, { contentHeight: 4000 })
            verify(view !== null)
            tryCompare(view, "interactive", true)
            view.contentY = 200
            view.flick(0, -300)
            tryVerify(() => view.contentY > 200)
            tryCompare(view, "moving", false, 2000)
            const slowDistance = view.contentY - 200
            verify(slowDistance > 0)

            view.contentY = 200
            view.flick(0, -1200)
            tryVerify(() => view.contentY > 200 + slowDistance)
            verify(view.flicking)
            const duringFlick = view.contentY
            tryVerify(() => view.contentY > duringFlick)
            tryCompare(view, "moving", false, 2500)
            verify(view.contentY - 200 > slowDistance)
        }

        function test_interruptAndResizeWhileFlicking() {
            const view = createTemporaryObject(flickableFixture, scene, { contentHeight: 4000 })
            verify(view !== null)
            tryCompare(view, "interactive", true)
            view.contentY = 300
            view.flick(0, -1200)
            tryVerify(() => view.contentY > 300)
            verify(view.flicking)
            mousePress(view, 60, 60)
            tryCompare(view, "flicking", false)
            const captured = view.contentY
            wait(100)
            verify(Math.abs(view.contentY - captured) <= 1)
            mouseRelease(view, 60, 60)
            view.flick(0, -1200)
            tryVerify(() => view.contentY > captured)
            view.contentHeight = view.height
            tryCompare(view, "interactive", false)
            tryCompare(view, "moving", false)
            tryCompare(view, "contentY", view.originY)
        }

        function test_disabledByHost() {
            const view = createTemporaryObject(flickableFixture, scene, { contentHeight: 1000 })
            verify(view !== null)
            tryCompare(view, "interactive", true)
            view.scrollingAllowed = false
            tryCompare(view, "interactive", false)
            mouseWheel(view, 60, 60, 0, -120, Qt.NoButton)
            wait(150)
            compare(view.contentY, view.originY)
            view.scrollingAllowed = true
            tryCompare(view, "interactive", true)
        }

        function test_touchpadVelocityThresholdAndReversal() {
            let history = Velocity.record([], 0, 0)
            history = Velocity.record(history, 2, 20)
            history = Velocity.record(history, 4, 40)
            compare(Velocity.releaseVelocity(history, 40, 2500), 0)

            history = Velocity.record([], 0, 0)
            history = Velocity.record(history, 30, 20)
            history = Velocity.record(history, 65, 40)
            verify(Velocity.releaseVelocity(history, 45, 2500) > 1000)
            compare(Velocity.releaseVelocity(history, 140, 2500), 0)

            history = Velocity.record(history, 40, 60)
            history = Velocity.record(history, 15, 80)
            verify(Velocity.releaseVelocity(history, 85, 2500) < -1000)
            compare(Velocity.releaseVelocity(history, 80, 500), -500)
        }

        function test_touchpadObserverOwnedByVisualViewport() {
            const view = createTemporaryObject(momentumFixture, scene)
            verify(view !== null)
            const m = view.momentum
            tryVerify(() => m.observer !== null)
            // Flickable may redirect its visual children to contentItem.
            verify(m.observer.parent === view || m.observer.parent === view.contentItem)
            compare(m.observer.target, null)
            compare(m.observer.blocking, false)

            m.enabled = false
            tryCompare(m.observer, "enabled", false)
            const replacement = createTemporaryObject(flickableFixture, scene)
            verify(replacement !== null)
            m.viewport = replacement
            tryVerify(() => m.observer !== null
                && (m.observer.parent === replacement || m.observer.parent === replacement.contentItem))
            m.enabled = true
            tryCompare(m.observer, "enabled", true)
        }

        function test_touchpadReleaseAndReengagement() {
            const view = createTemporaryObject(momentumFixture, scene)
            verify(view !== null)
            view.contentY = 300
            feedFastGesture(view, 1000)
            view.momentum.finish(1055)
            tryVerify(() => view.contentY > 300)
            verify(view.flicking)
            const position = view.contentY

            view.momentum.observeWheel(Qt.ScrollUpdate, 0, -10, 0, -10, 1100)
            tryCompare(view, "flicking", false)
            const stopped = view.contentY
            wait(100)
            verify(Math.abs(view.contentY - stopped) <= 1)
            verify(stopped >= position)
            view.momentum.finish(1200)
            verify(!view.flicking)
        }

        function test_touchpadViewportReplacementCancelsOldFlick() {
            const view = createTemporaryObject(momentumFixture, scene)
            const replacement = createTemporaryObject(flickableFixture, scene)
            verify(view !== null && replacement !== null)
            view.contentY = 300
            feedFastGesture(view, 1000)
            view.momentum.finish(1055)
            tryVerify(() => view.flicking)

            view.momentum.viewport = replacement
            tryCompare(view, "flicking", false)
            const stopped = view.contentY
            wait(100)
            verify(Math.abs(view.contentY - stopped) <= 1)
            verify(!replacement.flicking)
        }

        function test_touchpadSuppressesDuplicateAndUnconsumedInput() {
            const view = createTemporaryObject(momentumFixture, scene)
            verify(view !== null)
            view.contentY = 300

            feedFastGesture(view, 1000)
            view.momentum.observeWheel(Qt.ScrollMomentum, 0, -10, 0, -10, 1060)
            view.momentum.finish(1080)
            wait(100)
            verify(!view.flicking)
            compare(view.contentY, 300)

            // An angle-only wheel or scrolling consumed by an inner control
            // may be observed, but must never launch this viewport's flick.
            view.momentum.observeWheel(Qt.NoScrollPhase, 0, 0, 0, -120, 2000)
            view.momentum.recordPosition(500, 2020)
            view.momentum.finish(2025)
            view.momentum.observeWheel(Qt.ScrollUpdate, 0, -30, 0, -30, 3000)
            view.momentum.observeWheel(Qt.ScrollUpdate, 0, -40, 0, -40, 3020)
            view.momentum.finish(3025)
            wait(100)
            verify(!view.flicking)
            compare(view.contentY, 300)
        }

        function test_touchpadQueuedReleaseCancelledByNewGesture() {
            const view = createTemporaryObject(momentumFixture, scene)
            verify(view !== null)
            view.contentY = 300
            feedFastGesture(view, 1000)
            view.momentum.finish(1055)
            view.momentum.observeWheel(Qt.ScrollUpdate, 0, -10, 0, -10, 1060)
            wait(100)
            verify(!view.flicking)
            compare(view.contentY, 300)
        }
    }
}
