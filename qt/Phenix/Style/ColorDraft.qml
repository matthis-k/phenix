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
    readonly property var hsl: [Math.round(hue * 360) % 360, Math.round(color.hslSaturation * 100), Math.round(color.hslLightness * 100)]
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
    function setHslChannel(index, value) {
        const values = [hue, color.hslSaturation, color.hslLightness]
        values[index] = index === 0 ? ((value % 360) + 360) % 360 / 360 : clamp(value / 100)
        const c = Qt.hsla(values[0], values[1], values[2], 1)
        load(c)
        hue = values[0] // preserve a deliberate hue, including grey/black/white
    }
    function setHsvChannel(index, value) {
        if (index===0) hue=((value%360)+360)%360/360
        else if (index===1) saturation=clamp(value/100)
        else brightness=clamp(value/100)
    }
    function begin() {
        if (!start) start = [hue, saturation, brightness]
    }
    function finish() { start = null }
    function cancel() {
        if (!start) return false
        const values = start
        start = null
        hue = values[0]; saturation = values[1]; brightness = values[2]
        return true
    }
}
