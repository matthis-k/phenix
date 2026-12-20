import QtQuick
import qs.animations as Animations
import qs.services

Item {
    id: root

    enum Side {
        Top,
        Right,
        Bottom,
        Left
    }

    enum AnimationMode {
        None = 0,
        GrowAlong = 1,
        GrowAcross = 2,
        GrowAll = 3
    }

    property bool active: true
    property bool bgActive: active

    property int side: ActiveIndicator.Side.Top
    property int animationMode: ActiveIndicator.AnimationMode.GrowAll

    property real duration: Config.motion.medium
    property real bgOpacity: 0.3
    property real backgroundRadius: 0
    // Nominal shape before any group seams square the background.
    property real markerShapeRadius: backgroundRadius
    property var backgroundCorners: null
    property bool joinsAbove: false
    property bool joinsBelow: false
    property bool joinsLeft: false
    property bool joinsRight: false
    property real markerInset: 0
    property color color: Config.styling.activeIndicator

    readonly property bool horizontal: side === ActiveIndicator.Side.Top || side === ActiveIndicator.Side.Bottom
    readonly property bool vertical: !horizontal

    readonly property bool animateNormalAxis: (animationMode & ActiveIndicator.AnimationMode.GrowAlong) !== 0
    readonly property bool animateLengthAxis: (animationMode & ActiveIndicator.AnimationMode.GrowAcross) !== 0

    property real thickness: (horizontal ? height : width) * 0.1

    anchors.fill: parent
    clip: true

    Item {
        id: backgroundContent
        anchors.fill: parent

        property real t: bgActive ? 1 : 0

        Animations.NumberBehavior on t {
            duration: root.duration
            easingType: Easing.OutCubic
        }

        readonly property bool joined: root.joinsLeft || root.joinsRight || root.joinsAbove || root.joinsBelow
        readonly property real normalScale: root.animateNormalAxis && !joined ? t : 1.0
        readonly property real lengthScale: root.animateLengthAxis && !joined ? t : 1.0

        transform: Scale {
            xScale: root.horizontal ? backgroundContent.lengthScale : backgroundContent.normalScale
            yScale: root.horizontal ? backgroundContent.normalScale : backgroundContent.lengthScale

            origin.x: root.horizontal ? backgroundContent.width / 2 : (side === ActiveIndicator.Side.Left ? 0 : backgroundContent.width)
            origin.y: root.horizontal ? (side === ActiveIndicator.Side.Top ? 0 : backgroundContent.height) : backgroundContent.height / 2
        }

        opacity: backgroundContent.t

        JoinedSurface {
            objectName: "activeIndicatorFill"
            anchors.fill: parent
            joinsAbove: root.joinsAbove
            joinsBelow: root.joinsBelow
            joinsLeft: root.joinsLeft
            joinsRight: root.joinsRight
            color: root.color
            opacity: root.bgOpacity
            radius: root.backgroundRadius
            topLeftRadius: root.backgroundCorners?.[0] ?? resolved[0]
            topRightRadius: root.backgroundCorners?.[1] ?? resolved[1]
            bottomRightRadius: root.backgroundCorners?.[2] ?? resolved[2]
            bottomLeftRadius: root.backgroundCorners?.[3] ?? resolved[3]
        }
    }

    Item {
        id: content
        anchors.fill: parent

        property real t: active ? 1 : 0

        Animations.NumberBehavior on t {
            duration: root.duration
            easingType: Easing.OutCubic
        }

        readonly property real normalScale: root.animateNormalAxis ? t : 1.0
        readonly property real lengthScale: root.animateLengthAxis ? t : 1.0

        transform: Scale {
            id: mainScale

            xScale: root.horizontal ? content.lengthScale : content.normalScale
            yScale: root.horizontal ? content.normalScale : content.lengthScale

            origin.x: root.horizontal ? content.width / 2 : (side === ActiveIndicator.Side.Left ? 0 : content.width)
            origin.y: root.horizontal ? (side === ActiveIndicator.Side.Top ? 0 : content.height) : content.height / 2
        }

        opacity: content.t

        Rectangle {
            id: indicator
            objectName: "activeIndicatorMarker"
            color: root.color

            // The marker is a separate paint layer. A rectangular clip
            // cannot prevent it from painting over the rounded corners.
            readonly property real alongInset: Math.min(
                Math.max(root.markerInset, root.markerShapeRadius, root.backgroundRadius),
                (root.horizontal ? parent.width : parent.height) / 2)
            x: root.horizontal ? alongInset
                : root.side === ActiveIndicator.Side.Left ? root.markerInset : parent.width - width - root.markerInset
            y: root.vertical ? alongInset
                : root.side === ActiveIndicator.Side.Top ? root.markerInset : parent.height - height - root.markerInset
            width: root.vertical ? root.thickness : Math.max(0, parent.width - 2 * alongInset)
            height: root.horizontal ? root.thickness : Math.max(0, parent.height - 2 * alongInset)
            radius: Math.max(0, Math.min(root.markerShapeRadius, width / 2, height / 2))
        }
    }
}
