import QtQuick
import QtQuick.Controls.Basic
import qs.services

Slider {
    id: root

    property color accentColor: Config.colors.blue
    property color grooveColor: Config.styling.bg5
    property color indicatorColor: accentColor
    property real indicatorThickness: Config.controlMetrics.markerWidth
    property real trackGap: Config.controlMetrics.trackGap
    property real outerRadius: Config.controlMetrics.outerRadius
    property real innerRadius: Config.controlMetrics.innerRadius
    property real indicatorRadius: Config.controlMetrics.markerRadius
    readonly property real trackThickness: Math.max(0, horizontal ? availableHeight : availableWidth)
    readonly property real indicatorLength: trackThickness
    readonly property real bodyThickness: Math.max(0, Math.min(trackThickness, Config.controlMetrics.trackHeight))
    readonly property real axisPosition: horizontal ? visualPosition : 1 - position
    readonly property real axisExtent: Math.max(0, horizontal ? availableWidth : availableHeight)
    readonly property real gripWidth: Math.max(0, Math.min(indicatorThickness, axisExtent))
    readonly property real gripCenter: axisPosition * (axisExtent - gripWidth) + gripWidth / 2
    readonly property real leadingLength: Math.max(0, gripCenter - gripWidth / 2 - trackGap)
    readonly property real trailingStart: Math.min(axisExtent, gripCenter + gripWidth / 2 + trackGap)
    readonly property real trailingLength: Math.max(0, axisExtent - trailingStart)
    readonly property bool reverse: vertical || mirrored
    readonly property color activeTrackColor: enabled ? accentColor : Config.colorWithOpacity(accentColor, 0.35)

    implicitWidth: horizontal ? 160 : Config.controlMetrics.hitHeight
    implicitHeight: horizontal ? Config.controlMetrics.hitHeight : 160
    padding: Config.controlMetrics.padding
    hoverEnabled: true
    focusPolicy: Qt.TabFocus | Qt.ClickFocus

    // Two simple segments with rounded exterior ends and smaller interior
    // corners. Geometry is derived from the native Slider position.
    component TrackSegment: Rectangle {
        required property bool leading
        required property real extent
        required property real offset

        visible: extent > 0
        x: root.horizontal ? offset : (parent.width - width) / 2
        y: root.horizontal ? (parent.height - height) / 2 : offset
        width: root.horizontal ? extent : root.bodyThickness
        height: root.horizontal ? root.bodyThickness : extent
        radius: Math.min(root.outerRadius, root.bodyThickness / 2, extent / 2)
        readonly property real insetRadius: Math.min(root.innerRadius, radius)
        topLeftRadius: leading ? radius : insetRadius
        topRightRadius: root.horizontal ? (leading ? insetRadius : radius) : topLeftRadius
        bottomLeftRadius: root.horizontal ? topLeftRadius : (leading ? insetRadius : radius)
        bottomRightRadius: root.horizontal ? topRightRadius : bottomLeftRadius
        color: leading !== root.reverse ? root.activeTrackColor : root.grooveColor
    }

    background: Item {
        x: root.leftPadding
        y: root.topPadding
        width: root.availableWidth
        height: root.availableHeight

        TrackSegment {
            leading: true
            extent: root.leadingLength
            offset: 0
        }
        TrackSegment {
            leading: false
            extent: root.trailingLength
            offset: root.trailingStart
        }

        Rectangle {
            anchors.fill: parent
            anchors.margins: -1
            color: "transparent"
            radius: root.outerRadius > 0 ? root.outerRadius + 1 : 0
            border.width: root.visualFocus ? 1 : 0
            border.color: Config.styling.primaryAccent
        }
    }

    handle: Item {
        width: root.horizontal ? root.gripWidth : root.indicatorLength
        height: root.horizontal ? root.indicatorLength : root.gripWidth
        x: root.leftPadding + (root.horizontal ? root.axisPosition * (root.axisExtent - root.gripWidth) : (root.availableWidth - width) / 2)
        y: root.topPadding + (root.horizontal ? (root.availableHeight - height) / 2 : root.axisPosition * (root.axisExtent - root.gripWidth))
        Rectangle {
            anchors.centerIn: parent
            width: root.horizontal ? parent.width * (root.pressed ? 0.65 : 1) : parent.width
            height: root.horizontal ? parent.height : parent.height * (root.pressed ? 0.65 : 1)
            radius: Math.min(root.indicatorRadius, width / 2, height / 2)
            color: root.enabled ? root.indicatorColor : Config.styling.text2
        }
    }
}
