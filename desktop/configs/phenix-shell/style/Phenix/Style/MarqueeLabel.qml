import QtQuick

Item {
    id: root

    property alias text: label.text
    property alias textFormat: label.textFormat
    property alias font: label.font
    property alias color: label.color
    property alias labelObjectName: label.objectName
    property alias labelItem: label
    property bool motionEnabled: true
    property MotionPalette palette: PhenixConfig.motion
    readonly property bool motionAllowed: motionEnabled && palette.duration(MotionPalette.Change) > 0
    property bool autoplay: false
    property Item hoverTarget: root
    property Item focusTarget: hoverTarget
    readonly property bool keyboardFocused: !!focusTarget
        && (focusTarget.visualFocus ?? focusTarget.activeFocus)

    readonly property real naturalWidth: Math.ceil(label.implicitWidth)
    readonly property real travel: Math.max(0, naturalWidth - width)
    readonly property bool scrolling: motionAllowed && visible && width > 0
        && travel > 0 && (autoplay || hover.hovered || keyboardFocused) && intersectsClippedAncestors()
    readonly property real offset: motion.offset
    readonly property int startPauseMs: palette.marqueeStartPauseMs
    readonly property int endPauseMs: palette.marqueeEndPauseMs
    readonly property int travelDuration: palette.marqueeTravelDuration(travel)
    implicitWidth: naturalWidth
    implicitHeight: label.implicitHeight
    clip: true

    // Shell viewports and scroll content translate along x/y. Observe each item's
    // position so hidden pages and rows outside a flickable don't keep animating.
    function intersectsClippedAncestors() {
        let left = 0;
        let top = 0;
        for (let item = root; item.parent; item = item.parent) {
            left += item.x;
            top += item.y;
            const viewport = item.parent;
            if (viewport.clip && (left + root.width <= 0 || left >= viewport.width
                               || top + root.height <= 0 || top >= viewport.height))
                return false;
        }
        return true;
    }

    function restart() {
        if (!motion.ready)
            return;
        marquee.stop();
        motion.offset = 0;
        if (root.scrolling)
            marquee.start();
    }

    onScrollingChanged: restart()
    onTravelChanged: restart()
    onStartPauseMsChanged: restart()
    onEndPauseMsChanged: restart()
    onTravelDurationChanged: restart()
    onTextChanged: restart()
    Component.onCompleted: {
        motion.ready = true;
        restart();
    }

    HoverHandler {
        id: hover
        parent: root.hoverTarget
        enabled: !root.autoplay && root.motionAllowed && root.travel > 0
    }

    QtObject {
        id: motion
        property bool ready: false
        property real offset: 0
    }

    Text {
        id: label
        x: !root.scrolling ? 0
            : effectiveHorizontalAlignment === Text.AlignRight ? motion.offset - root.travel : -motion.offset
        width: root.scrolling ? root.naturalWidth : root.width
        textFormat: Text.PlainText
        maximumLineCount: 1
        elide: root.scrolling ? Text.ElideNone : Text.ElideRight
    }

    SequentialAnimation {
        id: marquee
        loops: Animation.Infinite
        PauseAnimation { duration: root.startPauseMs }
        NumberAnimation {
            target: motion
            property: "offset"
            from: 0
            to: root.travel
            duration: root.travelDuration
        }
        PauseAnimation { duration: root.endPauseMs }
        PropertyAction { target: motion; property: "offset"; value: 0 }
    }
}
