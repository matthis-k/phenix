import QtQuick

Item {
    id: dial
    required property var services
    required property var descriptor
    required property real value
    signal edited(real angle)
    signal finished()

    property bool compact: false
    property real draft: NaN
    readonly property real displayAngle: Number.isFinite(draft) ? draft : value
    readonly property real radius: Math.max(1, Math.min(width, height) / 2 - (compact ? 8 : 30))
    readonly property real low: Number(descriptor.kind?.min ?? -180)
    readonly property real high: Number(descriptor.kind?.max ?? 180)
    readonly property var ticks: services.sliderStops(descriptor)

    implicitWidth: compact ? 48 : 250
    implicitHeight: implicitWidth
    activeFocusOnTab: true
    Accessible.role: Accessible.Slider
    Accessible.name: (descriptor.label || qsTr("Guide angle")) + ": " + String(Number(displayAngle.toFixed(2))) + "°"
    Accessible.description: qsTr("Drag around the dial. Arrow keys adjust by one degree.")

    function change(next) {
        const bounded = Math.max(low, Math.min(high, next))
        if (bounded === displayAngle) return
        draft = bounded
        edited(bounded)
    }
    function sample(point) {
        const dx = point.x - width / 2
        const dy = point.y - height / 2
        if (Math.hypot(dx, dy) < radius * 0.30) return
        // Rotating clockwise from twelve o'clock is positive, as in the
        // construction engine's screen-coordinate tangent rotation.
        let raw = Math.atan2(dx, -dy) * 180 / Math.PI
        if (low >= 0 && high > 180 && raw < 0) raw += 360
        const nearest = services.sliderValue(descriptor, services.sliderFraction(descriptor, raw))
        // There is just one bottom tick on the dial. If the gesture passes
        // through it, keep the current approach side to avoid ±180 flicker.
        const halfTurn = low <= -180 && high >= 180 && Math.abs(nearest) === 180
        change(halfTurn ? (displayAngle < 0 || (displayAngle === 0 && raw < 0) ? -180 : 180) : nearest)
    }
    function finish() {
        finished()
        draft = NaN
    }
    function step(delta) {
        change(displayAngle + delta)
        finish()
    }
    Keys.onLeftPressed: step(-1)
    Keys.onDownPressed: step(-1)
    Keys.onRightPressed: step(1)
    Keys.onUpPressed: step(1)
    Keys.onPressed: event => {
        if (event.key === Qt.Key_Home) { change(0); finish(); event.accepted = true }
    }

    Canvas {
        id: face
        anchors.fill: parent
        readonly property color ink: dial.services.uiOnSurface
        readonly property color muted: dial.services.uiOnSurfaceVariant
        readonly property color track: dial.services.uiOutline
        readonly property color accent: dial.services.uiPrimary
        readonly property color surface: dial.services.uiSurface
        readonly property color area: dial.services.uiSelected
        readonly property real angle: dial.displayAngle
        readonly property bool focused: dial.activeFocus
        onInkChanged: requestPaint()
        onMutedChanged: requestPaint()
        onTrackChanged: requestPaint()
        onAccentChanged: requestPaint()
        onSurfaceChanged: requestPaint()
        onAreaChanged: requestPaint()
        onAngleChanged: requestPaint()
        onFocusedChanged: requestPaint()
        onWidthChanged: requestPaint()
        onHeightChanged: requestPaint()
        Connections {
            target: dial
            function onTicksChanged() { face.requestPaint() }
            function onRadiusChanged() { face.requestPaint() }
        }
        onPaint: {
            const ctx = getContext("2d")
            const cx = width / 2, cy = height / 2, r = dial.radius
            const top = -Math.PI / 2, a = top + angle * Math.PI / 180
            const labelRadius = r + 19
            const small = dial.compact
            const grip = small ? 4.5 : 7.5
            const ray = (angle, distance) => [cx + Math.cos(angle) * distance, cy + Math.sin(angle) * distance]
            const segment = (a, b) => { ctx.moveTo(a[0], a[1]); ctx.lineTo(b[0], b[1]) }
            ctx.clearRect(0, 0, width, height)
            ctx.lineCap = "round"
            // The chosen sweep is distinct from the draggable radius.
            if (Math.abs(angle) > 0.0001) {
                ctx.fillStyle = area.toString()
                ctx.beginPath()
                ctx.moveTo(cx, cy)
                ctx.arc(cx, cy, r * (small ? 0.76 : 0.64), top, a, angle < 0)
                ctx.closePath()
                ctx.fill()
                ctx.strokeStyle = accent.toString()
                ctx.lineWidth = 2
                ctx.beginPath()
                ctx.arc(cx, cy, r * (small ? 0.76 : 0.64), top, a, angle < 0)
                ctx.stroke()
            }

            ctx.strokeStyle = (focused ? accent : track).toString()
            ctx.lineWidth = focused ? 2 : 1.4
            ctx.beginPath()
            ctx.arc(cx, cy, r, 0, Math.PI * 2)
            ctx.stroke()

            ctx.textAlign = "center"
            ctx.textBaseline = "middle"
            ctx.font = "11px sans-serif"
            for (const tick of dial.ticks) {
                if (tick === -180 && dial.high >= 180) continue
                if (tick === 360 && dial.low === 0) continue
                const mark = top + tick * Math.PI / 180
                const isSelected = Math.abs(tick - angle) < 0.01 || (tick === 180 && angle === -180)
                ctx.strokeStyle = (isSelected ? accent : muted).toString()
                ctx.lineWidth = isSelected ? 2 : 1
                ctx.beginPath()
                segment(ray(mark, r - (small ? 2 : 4)), ray(mark, r + (small ? 2 : 5)))
                ctx.stroke()
                ctx.fillStyle = (isSelected ? accent : muted).toString()
                const [tx, ty] = ray(mark, labelRadius)
                if (!small) ctx.fillText((tick < 0 ? "−" + String(-tick) : String(tick)) + "°", tx, ty)
            }

            ctx.strokeStyle = ink.toString()
            ctx.lineWidth = 2
            ctx.beginPath()
            segment([cx, cy], ray(top, r))
            ctx.stroke()

            ctx.strokeStyle = accent.toString()
            ctx.lineWidth = 2
            ctx.beginPath()
            for (let d = small ? 4 : 7; d <= r - grip - 2; d += small ? 4 : 8)
                segment(ray(a, d), ray(a, Math.min(d + (small ? 1.6 : 2.5), r - grip - 2)))
            ctx.stroke()

            ctx.fillStyle = ink.toString()
            ctx.beginPath()
            ctx.arc(cx, cy, small ? 1.6 : 2.5, 0, 2 * Math.PI)
            ctx.fill()
            const [px, py] = ray(a, r)
            ctx.lineWidth = 2.5
            ctx.fillStyle = surface.toString()
            ctx.beginPath()
            ctx.arc(px, py, grip, 0, 2 * Math.PI)
            ctx.fill()
            ctx.stroke()
            ctx.fillStyle = accent.toString()
            ctx.beginPath()
            ctx.arc(px, py, small ? 1.8 : 3.5, 0, 2 * Math.PI)
            ctx.fill()
        }
    }

    DragHandler {
        target: null
        dragThreshold: 0
        grabPermissions: PointerHandler.CanTakeOverFromItems | PointerHandler.CanTakeOverFromHandlersOfDifferentType
        onActiveChanged: {
            if (active) {
                dial.forceActiveFocus(Qt.MouseFocusReason)
                dial.sample(centroid.position)
            } else {
                dial.finish()
            }
        }
        onCentroidChanged: if (active) dial.sample(centroid.position)
    }
    TapHandler {
        onTapped: point => {
            dial.forceActiveFocus(Qt.MouseFocusReason)
            dial.sample(point.position)
            dial.finish()
        }
    }
}
