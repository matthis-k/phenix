import QtQuick
import "RadialGeometry.js" as Geometry

// Paint only. No mouse, stylus, command or windowing assumptions.
Canvas {
    id: face

    required property var sectors
    property int activeIndex: -1
    property real hubRadius: width * 0.13
    property string hubLabel: ""
    property color hubFill: tones.window
    property Tones tones: PhenixConfig.tones
    property real separator: PhenixConfig.spacingUnit / 4
    property real corner: PhenixConfig.baseRadius / 2
    property string highlightAccent: "primary"

    renderTarget: Canvas.Image
    antialiasing: true

    onSectorsChanged: requestPaint()
    onActiveIndexChanged: requestPaint()
    onHubLabelChanged: requestPaint()
    onHubRadiusChanged: requestPaint()
    onHubFillChanged: requestPaint()
    onCornerChanged: requestPaint()
    onSeparatorChanged: requestPaint()
    onHighlightAccentChanged: requestPaint()
    onWidthChanged: requestPaint()
    onHeightChanged: requestPaint()
    onVisibleChanged: if (visible) requestPaint()
    Connections {
        target: face.tones
        function onCardChanged() { face.requestPaint() }
        function onControlChanged() { face.requestPaint() }
        function onTextChanged() { face.requestPaint() }
        function onAccentChanged() { face.requestPaint() }
        function onAccentRolesChanged() { face.requestPaint() }
        function onPaletteColorsChanged() { face.requestPaint() }
        function onGrooveChanged() { face.requestPaint() }
    }

    onPaint: {
        const ctx = getContext("2d")
        ctx.reset()
        ctx.clearRect(0, 0, width, height)
        const center = width / 2
        const accent = tones.resolveAccent(highlightAccent, tones.accent)
        ctx.textAlign = "center"
        ctx.textBaseline = "middle"
        ctx.font = "13px sans-serif"
        function fitText(label, maxWidth) {
            let text = String(label || "")
            if (ctx.measureText(text).width <= maxWidth) return text
            for (const _ of text) {
                text = Array.from(text).slice(0, -1).join("")
                if (ctx.measureText(text + "…").width <= maxWidth) return text + "…"
            }
            return ""
        }
        for (const sector of sectors) {
            const item = sector.item
            const gap = Geometry.inset(sector.start, sector.end, Math.min(separator, (sector.end - sector.start) * 0.12))
            const enabled = item.enabled !== false
            const active = sector.index === activeIndex && enabled
            Geometry.annulus(ctx, center, sector.start + gap, sector.end - gap,
                             sector.inner, sector.outer,
                             (active ? tones.control : tones.card).toString(),
                             (active ? accent : tones.groove).toString(), active ? 2 : 1, corner)
            const label = item.label + (item.children?.length ? " ›" : "")
            const box = Geometry.labelBox(sector.start, sector.end, 9, sector.inner, sector.outer, center)
            ctx.fillStyle = (enabled ? tones.text : Qt.alpha(tones.text, 0.48)).toString()
            if (box.halfWidth >= 6)
                ctx.fillText(fitText(label, box.halfWidth * 2 - 3), box.x, box.y)
        }
        ctx.beginPath()
        ctx.arc(center, center, hubRadius, 0, 2 * Math.PI)
        ctx.fillStyle = hubFill.toString()
        ctx.fill()
        ctx.strokeStyle = tones.groove.toString()
        ctx.lineWidth = 1
        ctx.stroke()
        ctx.fillStyle = tones.text.toString()
        ctx.fillText(fitText(hubLabel, hubRadius * 1.65), center, center)
    }
}
