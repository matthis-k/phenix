import QtQuick
import "RadialGeometry.js" as Geometry

FocusScope {
    id: menu

    // [{ id, label, enabled?, children? }]. The host owns the action and key binding.
    property var actions: []
    property string closeLabel: qsTr("Close")
    property string backLabel: qsTr("Back")
    property real innerFraction: 0.36
    property MotionPalette motion: PhenixConfig.motion
    property Tones tones: PhenixConfig.tones
    property string accentName: "primary"
    signal chosen(string actionId)
    signal dismissed()

    implicitWidth: PhenixConfig.spacingUnit * 82
    implicitHeight: implicitWidth

    property var path: []
    property int _levelRevision: 0
    readonly property int entranceDuration: motion.duration(MotionPalette.Enter)
    property int activeIndex: -1
    readonly property var level: path.length ? path[path.length - 1].children : actions
    readonly property real diameter: Math.min(width, height)
    readonly property real rim: Math.max(0, diameter / 2 - PhenixConfig.layout.textPair)
    readonly property real innerRadius: rim * Math.max(0.18, Math.min(innerFraction, 0.68))
    readonly property var sectors: Geometry.layoutRing(level, innerRadius, rim, PhenixConfig.controlHeight, null)

    onActionsChanged: reset()
    onLevelChanged: _levelRevision++
    onEntranceDurationChanged: {
        if (entranceDuration === 0 && entrance?.running) {
            entrance.stop()
            face.opacity = 1
        }
    }
    function reset() { path = []; activeIndex = -1 }
    function enter() {
        reset()
        entrance.stop()
        if (entranceDuration > 0) {
            face.opacity = 0
            entrance.start()
        } else {
            face.opacity = 1
        }
    }

    NumberAnimation {
        id: entrance
        target: face
        property: "opacity"
        from: 0
        to: 1
        duration: menu.entranceDuration
        easing.type: menu.motion.easingType(MotionPalette.Enter)
    }

    function back() {
        if (!path.length) { dismissed(); return }
        const previous = path[path.length - 1]
        path = path.slice(0, -1)
        activeIndex = level.indexOf(previous)
    }

    function rotate(step) {
        const count = level.length
        if (!count) return
        let i = activeIndex < 0 ? (step < 0 ? 0 : count - 1) : activeIndex
        for (let n = 0; n < count; ++n) {
            i = (i + step + count) % count
            if (level[i].enabled !== false) { activeIndex = i; return }
        }
    }

    function activate(index) {
        const item = level[index]
        if (!item || item.enabled === false) return
        if (item.children?.length) {
            path = path.concat(item)
            activeIndex = -1
        } else {
            chosen(String(item.id))
        }
    }

    Keys.onLeftPressed: rotate(-1)
    Keys.onUpPressed: rotate(-1)
    Keys.onRightPressed: rotate(1)
    Keys.onDownPressed: rotate(1)
    // Navigation may repeat while held. Activation and back must not.
    Keys.onReturnPressed: event => { if (!event.isAutoRepeat) activate(activeIndex) }
    Keys.onEnterPressed: event => { if (!event.isAutoRepeat) activate(activeIndex) }
    Keys.onSpacePressed: event => { if (!event.isAutoRepeat) activate(activeIndex) }
    Keys.onEscapePressed: event => { if (!event.isAutoRepeat) back() }
    Keys.onBackPressed: event => { if (!event.isAutoRepeat) back() }

    RadialSurface {
        id: face
        width: menu.diameter
        height: width
        anchors.centerIn: parent
        sectors: menu.sectors
        activeIndex: menu.activeIndex
        hubRadius: Math.max(0, menu.innerRadius - PhenixConfig.layout.textPair)
        hubLabel: menu.path.length ? menu.backLabel : menu.closeLabel
        tones: menu.tones
        highlightAccent: menu.accentName
        // The layout and pointer positions do not move while the menu fades in.


        function sectorAt(p) {
            return Geometry.hit(menu.sectors, p.x, p.y, width / 2, separator)
        }

        HoverHandler {
            onPointChanged: {
                if (!hovered) return
                menu.activeIndex = face.sectorAt(point.position)?.index ?? -1
            }
            onHoveredChanged: if (!hovered) menu.activeIndex = -1
        }

        // A release must select the same action the pointer actually pressed.
        // Entries and submenus can change before a touch or mouse release.
        readonly property int hubTarget: -2
        readonly property int noTarget: -1
        function targetAt(pos) {
            const hit = sectorAt(pos)
            if (hit)
                return hit.index
            return Math.hypot(pos.x - width / 2, pos.y - height / 2) <= menu.innerRadius ? hubTarget : noTarget
        }

        TapHandler {
            id: tap
            acceptedButtons: Qt.LeftButton
            property int pressedTarget: face.noTarget
            property int pressedRevision: -1
            onPressedChanged: {
                if (pressed) {
                    pressedTarget = face.targetAt(point.position)
                    pressedRevision = menu._levelRevision
                }
            }
            onTapped: point => {
                const target = face.targetAt(point.position)
                if (tap.pressedRevision !== menu._levelRevision || target !== tap.pressedTarget)
                    return
                if (target >= 0)
                    menu.activate(target)
                else if (target === face.hubTarget)
                    menu.back()
            }
        }

        Item {
            anchors.centerIn: parent
            objectName: "radialHubAction"
            width: face.hubRadius * 2
            height: width
            visible: width > 0
            Accessible.role: Accessible.Button
            Accessible.name: face.hubLabel
            Accessible.focusable: true
            Accessible.onPressAction: menu.back()
        }

        Repeater {
            model: face.sectors
            delegate: Item {
                required property var modelData
                readonly property var box: Geometry.labelBox(modelData.start, modelData.end, 9,
                    modelData.inner, modelData.outer, face.width / 2)
                x: box.x - box.halfWidth
                y: box.y - 10
                width: box.halfWidth * 2
                height: 20
                Accessible.role: Accessible.MenuItem
                Accessible.name: modelData.item.label
                Accessible.focusable: modelData.item.enabled !== false
                Accessible.onPressAction: menu.activate(modelData.index)
                enabled: modelData.item.enabled !== false
            }
        }
    }
}
