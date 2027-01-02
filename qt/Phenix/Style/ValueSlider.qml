import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import "Paint.js" as Paint

Slider {
    id: root

    readonly property Item paletteSurface: Paint.enclosingSurface(root)
    property Tones tones: paletteSurface?.tones ?? PhenixConfig.tones
    property int hitHeight: PhenixConfig.controlHeight
    property real bodyHeight: PhenixConfig.layout.sliderBodyHeight(hitHeight)
    property real naturalLength: PhenixConfig.layout.sliderNaturalLength
    property real maximumLength: PhenixConfig.layout.sliderMaximumLength
    property color focusColor: tones.accent
    property color mutedIndicator: Qt.alpha(tones.text, 0.60)
    property color accentColor: tones.accent
    // De-emphasize the track without changing whether its value is editable.
    property bool subdued: false
    property color grooveColor: tones.groove
    // Optional normalized color sampling for the same split-track geometry.
    // Volume, brightness and other existing consumers retain solid styling.
    property var trackColorAt: null
    property bool interactionPressed: pressed
    property color indicatorColor: accentColor
    property real indicatorThickness: PhenixConfig.spacingUnit
    property real trackGap: PhenixConfig.spacingUnit
    property real outerRadius: PhenixConfig.baseRadius
    property real innerRadius: outerRadius / 3
    property real indicatorRadius: outerRadius / 4
    readonly property real trackThickness: Math.max(0, horizontal ? availableHeight : availableWidth)
    readonly property real indicatorLength: trackThickness
    readonly property real bodyThickness: Math.max(0, Math.min(trackThickness, bodyHeight))
    readonly property real axisPosition: horizontal ? visualPosition : 1 - position
    readonly property real axisExtent: Math.max(0, horizontal ? availableWidth : availableHeight)
    readonly property real gripWidth: Math.max(0, Math.min(indicatorThickness, axisExtent))
    readonly property real gripCenter: axisPosition * (axisExtent - gripWidth) + gripWidth / 2
    readonly property real leadingLength: Math.max(0, gripCenter - gripWidth / 2 - trackGap)
    readonly property real trailingStart: Math.min(axisExtent, gripCenter + gripWidth / 2 + trackGap)
    readonly property real trailingLength: Math.max(0, axisExtent - trailingStart)
    readonly property bool reverse: vertical || mirrored
    readonly property color activeTrackColor: enabled && !subdued ? accentColor : Qt.alpha(accentColor, 0.35)

    implicitWidth: horizontal ? naturalLength : hitHeight
    implicitHeight: horizontal ? hitHeight : naturalLength
    Layout.maximumWidth: horizontal ? maximumLength : Infinity
    Layout.maximumHeight: vertical ? maximumLength : Infinity
    padding: 0
    hoverEnabled: true
    focusPolicy: Qt.TabFocus | Qt.ClickFocus

    // Two simple segments with rounded exterior ends and smaller interior
    // corners. Geometry is derived from the native Slider position.
    component TrackSegment: Rectangle {
        id: segment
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
        function sample(fraction) {
            if (!root.trackColorAt) return color
            const axis = Math.max(0, Math.min(1,(offset+extent*fraction)/Math.max(1,root.axisExtent)))
            const sampled = root.trackColorAt(root.reverse ? 1-axis : axis)
            return root.enabled && !root.subdued ? sampled : Qt.alpha(sampled,.35)
        }
        gradient: root.trackColorAt ? channelGradient : null
        Gradient {
            id: channelGradient
            orientation: root.horizontal ? Gradient.Horizontal : Gradient.Vertical
            GradientStop { position: 0; color: segment.sample(0) }
            GradientStop { position: 1/6; color: segment.sample(1/6) }
            GradientStop { position: 2/6; color: segment.sample(2/6) }
            GradientStop { position: 3/6; color: segment.sample(3/6) }
            GradientStop { position: 4/6; color: segment.sample(4/6) }
            GradientStop { position: 5/6; color: segment.sample(5/6) }
            GradientStop { position: 1; color: segment.sample(1) }
        }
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
            objectName: "sliderFocusRing"
            anchors.fill: parent
            anchors.margins: -1
            color: "transparent"
            radius: root.outerRadius > 0 ? root.outerRadius + 1 : 0
            border.width: root.visualFocus ? 1 : 0
            border.color: Paint.focusInk(root.focusColor,
                root.paletteSurface?.contentBackdrop ?? root.tones.card, root.tones.text)
        }
    }

    handle: Item {
        width: root.horizontal ? root.gripWidth : root.indicatorLength
        height: root.horizontal ? root.indicatorLength : root.gripWidth
        x: root.leftPadding + (root.horizontal ? root.axisPosition * (root.axisExtent - root.gripWidth) : (root.availableWidth - width) / 2)
        y: root.topPadding + (root.horizontal ? (root.availableHeight - height) / 2 : root.axisPosition * (root.axisExtent - root.gripWidth))
        Rectangle {
            anchors.centerIn: parent
            width: root.horizontal ? parent.width * (root.interactionPressed ? 0.65 : 1) : parent.width
            height: root.horizontal ? parent.height : parent.height * (root.interactionPressed ? 0.65 : 1)
            radius: Math.min(root.indicatorRadius, width / 2, height / 2)
            color: root.enabled ? root.indicatorColor : root.mutedIndicator
        }
    }
}
