import QtQuick
import "ScrollVelocity.js" as Velocity

// Observe native high-resolution scrolling without taking the wheel event.
// Only hand off the release speed to Flickable when it lacks native momentum.
QtObject {
    id: root

    required property Flickable viewport
    property bool enabled: false
    property bool horizontal: false

    property bool _tracking: false
    property Flickable _syntheticFlickViewport: null
    property int _generation: 0
    property real _lastInputTime: -1
    property var _history: []
    property bool _completed: false
    property WheelHandler observer: null

    function position() {
        return horizontal ? viewport.contentX : viewport.contentY
    }

    function abort() {
        ++_generation
        _tracking = false
        _lastInputTime = -1
        _history = []
        // Handler.parent may be the Flickable's contentItem, not the Flickable.
        const previousViewport = _syntheticFlickViewport
        _syntheticFlickViewport = null
        if (previousViewport)
            previousViewport.cancelFlick()
    }

    function observeWheel(phase, pixelX, pixelY, angleX, angleY, time) {
        if (!enabled || !viewport)
            return

        // Qt versions with a phase property explicitly distinguish platform
        // momentum. Older Qt still reports release via WheelHandler.active.
        if (phase !== undefined && phase === Qt.ScrollMomentum) {
            abort()
            return
        }
        if (phase !== undefined && phase === Qt.ScrollBegin)
            abort()
        if (phase !== undefined && phase === Qt.ScrollEnd)
            return

        if (!pixelX && !pixelY) {
            if (angleX || angleY)
                abort() // conventional wheel events keep their native behavior
            return
        }
        if (phase !== undefined && phase === Qt.NoScrollPhase) {
            abort()
            return
        }

        const delta = horizontal ? pixelX : pixelY
        const crossDelta = horizontal ? pixelY : pixelX
        if (!delta || Math.abs(crossDelta) > Math.abs(delta)) {
            abort() // leave horizontal tab navigation and other axes alone
            return
        }
        if (!_tracking) {
            abort() // re-engaging cancels a previous handoff, even if queued
            _tracking = true
            _history = Velocity.record([], position(), time)
        }
        _lastInputTime = time
    }

    // Use real content displacement rather than raw deltas. A nested or
    // wheel-consuming child that did not move this viewport cannot fling it.
    function recordPosition(value, time) {
        if (_tracking && time >= _lastInputTime && time - _lastInputTime < 60)
            _history = Velocity.record(_history, value, time)
    }

    function finish(time) {
        if (!_tracking)
            return
        const speed = viewport && enabled
            ? Velocity.releaseVelocity(_history, time, viewport.maximumFlickVelocity) : 0
        abort()
        if (!speed)
            return

        const generation = _generation
        const target = viewport
        // WheelHandler deactivates while Qt is still delivering ScrollEnd.
        // Wait until Flickable has finished processing that event.
        Qt.callLater(() => {
            if (!target || generation !== root._generation || !root.enabled || root.viewport !== target
                || !target.visible || target.dragging || target.flicking)
                return
            const atStart = root.horizontal ? target.atXBeginning : target.atYBeginning
            const atEnd = root.horizontal ? target.atXEnd : target.atYEnd
            if (speed < 0 ? atStart : atEnd)
                return

            // Flickable.flick takes content-item velocity, the opposite sign
            // of the contentX/contentY offset velocity sampled above.
            target.flick(root.horizontal ? -speed : 0, root.horizontal ? 0 : -speed)
            root._syntheticFlickViewport = target.flicking ? target : null
        })
    }

    onEnabledChanged: if (!enabled) abort()
    onHorizontalChanged: abort()

    // A PointerHandler must be constructed with a visual Item as its QObject
    // parent. Reparenting a handler declared in a QtObject can cause Qt to
    // treat that non-visual old parent as a QQuickItem.
    function releaseObserver() {
        const previous = observer
        observer = null
        if (previous) {
            previous.enabled = false
            previous.destroy()
        }
    }

    function attachObserver() {
        abort()
        releaseObserver()
        if (viewport)
            observer = observerFactory.createObject(viewport)
    }

    onViewportChanged: if (_completed) attachObserver()
    Component.onCompleted: {
        _completed = true
        attachObserver()
    }
    Component.onDestruction: {
        _completed = false
        abort()
        releaseObserver()
    }

    readonly property Component observerFactory: Component {
        WheelHandler {
            target: null
            blocking: false
            orientation: root.horizontal ? Qt.Horizontal : Qt.Vertical
            acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad
            acceptedModifiers: Qt.NoModifier
            enabled: root.enabled && root.viewport !== null
            onWheel: event => root.observeWheel(event.phase, event.pixelDelta.x, event.pixelDelta.y,
                event.angleDelta.x, event.angleDelta.y, Date.now())
            onActiveChanged: if (!active) root.finish(Date.now())
        }
    }

    property Connections movement: Connections {
        target: root.viewport
        function onContentXChanged() {
            if (root.horizontal)
                root.recordPosition(root.viewport.contentX, Date.now())
        }
        function onContentYChanged() {
            if (!root.horizontal)
                root.recordPosition(root.viewport.contentY, Date.now())
        }
        function onFlickingChanged() {
            if (root.viewport && root._syntheticFlickViewport === root.viewport && !root.viewport.flicking)
                root._syntheticFlickViewport = null
        }
        function onVisibleChanged() {
            if (!root.viewport.visible)
                root.abort()
        }
    }
}
