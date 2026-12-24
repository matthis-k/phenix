import QtQuick

Item {
    id: root

    property bool expanded: false
    property bool animationEnabled: true
    property MotionPalette palette: PhenixConfig.motion
    property int motionRole: MotionPalette.Disclosure
    property int durationOverride: -1
    property Item restoreFocusTo: null
    // Supply intrinsic height for a body whose actual height is allocated by
    // this viewport. Zero is a valid measurement (e.g. empty or loading).
    property real naturalContentHeight: -1

    // Layout height is derived from one value. A parent must not animate it again.
    readonly property real progress: timeline.progress
    readonly property bool presenting: expanded || progress > 0
    readonly property var primaryContent: contentContainer.children.length === 1 ? contentContainer.children[0] : null
    readonly property real contentHeight: {
        if (naturalContentHeight >= 0)
            return naturalContentHeight;
        if (primaryContent?.implicitHeight > 0)
            return primaryContent.implicitHeight;
        return Math.max(0, contentContainer.childrenRect.y + contentContainer.childrenRect.height);
    }
    readonly property int motionDuration: {
        const themed = palette.duration(motionRole);
        return animationEnabled && themed > 0 ? (durationOverride >= 0 ? durationOverride : themed) : 0;
    }
    property alias contentItem: contentContainer
    default property alias content: contentContainer.data

    implicitWidth: Math.max(0, primaryContent?.implicitWidth > 0
        ? primaryContent.implicitWidth : contentContainer.childrenRect.x + contentContainer.childrenRect.width)
    implicitHeight: contentHeight * progress
    visible: presenting
    clip: true

    function retarget() {
        const destination = expanded ? 1 : 0;
        if (!timeline?.ready)
            return;
        // On interruption the new movement starts from the painted position.
        movement.stop();
        if (motionDuration <= 0 || Math.abs(destination - progress) < 0.0001) {
            timeline.progress = destination;
            return;
        }
        movement.from = progress;
        movement.to = destination;
        movement.duration = Math.max(1, Math.round(motionDuration * Math.abs(destination - progress)));
        movement.start();
    }

    onExpandedChanged: {
        if (!expanded && timeline?.bodyHadFocus) {
            timeline.bodyHadFocus = false;
            if (restoreFocusTo?.visible && restoreFocusTo.enabled)
                restoreFocusTo.forceActiveFocus(Qt.OtherFocusReason);
        }
        retarget();
    }
    onMotionDurationChanged: retarget()

    QtObject {
        id: timeline
        property real progress: 0
        property bool ready: false
        property bool bodyHadFocus: false
    }

    NumberAnimation {
        id: movement
        target: timeline
        property: "progress"
        easing.type: root.palette.easingType(root.motionRole)
    }

    Component.onCompleted: {
        timeline.progress = root.expanded ? 1 : 0;
        timeline.ready = true;
    }

    FocusScope {
        id: contentContainer

        width: root.width
        height: root.contentHeight
        enabled: root.expanded

        // Software Qt Quick can leave transformed Shape pixels outside a
        // moving clip. Composite the whole body first, then clip one image.
        // Leave the normal renderer path and settled frames unlayered.
        layer.enabled: movement.running && root.GraphicsInfo.api === GraphicsInfo.Software

        onActiveFocusChanged: {
            if (root.expanded)
                timeline.bodyHadFocus = activeFocus;
        }
    }
}
