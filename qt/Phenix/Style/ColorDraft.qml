import QtQuick

// Color math and provisional state only. The consumer controls persistence.
QtObject {
    id: root
    property real hue: 0
    property real saturation: 0
    property real brightness: 1
    readonly property color color: Qt.hsva(hue, saturation, brightness, 1)
    readonly property var rgb: [color.r, color.g, color.b].map(n => Math.round(n * 255))
    readonly property string hex: "#" + rgb.map(n => n.toString(16).padStart(2, "0")).join("")
    // HSL saturation is undefined at black/white; keep the user's last
    // deliberate saturation so raising/lowering lightness restores the hue.
    property real hslMemory: 0
    readonly property real hslSaturation: color.hslLightness > 0 && color.hslLightness < 1 ? color.hslSaturation : hslMemory
    readonly property real hslLightness: color.hslLightness
    readonly property var hsl: [Math.round(hue * 360) % 360, Math.round(hslSaturation * 100), Math.round(hslLightness * 100)]
    onColorChanged: if (color.hslLightness > 0 && color.hslLightness < 1) hslMemory = color.hslSaturation
    property var start: null

    function clamp(n) { return Math.max(0, Math.min(1, n)) }
    function load(c) {
        if (c.hsvHue >= 0) hue = c.hsvHue
        saturation = c.hsvSaturation
        brightness = c.hsvValue
    }
    function loadRgb(values) {
        if (!values || values.length !== 3) return false
        const n = Array.from(values).map(Number)
        if (!n.every(v => Number.isFinite(v) && v >= 0 && v <= 255)) return false
        const [r,g,b] = n.map(v=>v/255)
        const hi=Math.max(r,g,b), lo=Math.min(r,g,b), delta=hi-lo
        hue=delta===0?0:(hi===r?(g-b)/delta+6:hi===g?(b-r)/delta+2:(r-g)/delta+4)%6/6
        saturation=hi===0?0:delta/hi
        brightness=hi
        return true
    }
    function loadHex(value) {
        const s = String(value).trim().replace(/^#/, "")
        return /^[0-9a-fA-F]{6}$/.test(s) && loadRgb([0,2,4].map(i => parseInt(s.slice(i,i+2),16)))
    }
    function setRgbChannel(index, value) {
        const values = rgb.slice()
        values[index] = value
        return loadRgb(values)
    }
    function setHsl(h, s, l) {
        h = ((h % 1) + 1) % 1
        s = clamp(s); l = clamp(l)
        const c = Qt.hsla(h, s, l, 1)
        load(c)
        hue = h
        hslMemory = s
    }
    function setHslChannel(index, value) {
        const values = [hue, hslSaturation, hslLightness]
        values[index] = index === 0 ? ((value % 360) + 360) % 360 / 360 : clamp(value / 100)
        setHsl(values[0], values[1], values[2])
    }
    function setHsvChannel(index, value) {
        if (index===0) hue=((value%360)+360)%360/360
        else if (index===1) saturation=clamp(value/100)
        else brightness=clamp(value/100)
    }
    function begin() {
        if (!start) start = [hue, saturation, brightness, hslMemory]
    }
    function finish() { start = null }
    function cancel() {
        if (!start) return false
        const values = start
        start = null
        hue = values[0]; saturation = values[1]; brightness = values[2]
        if (values.length > 3) hslMemory = values[3]
        return true
    }
}
