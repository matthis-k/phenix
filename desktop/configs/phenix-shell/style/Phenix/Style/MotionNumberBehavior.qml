import QtQuick

Behavior {
    id: root

    property MotionPalette palette: PhenixConfig.motion
    property int role: MotionPalette.Change
    property int durationOverride: -1
    property int easingOverride: -1
    property list<real> bezierOverride: []

    readonly property int effectiveDuration: {
        const themed = palette.duration(role);
        return themed > 0 && durationOverride >= 0 ? durationOverride : themed;
    }

    // Consumers can use their own enabled binding without accidentally
    // overriding the reduced-motion policy.
    NumberAnimation {
        duration: root.effectiveDuration
        easing.type: root.easingOverride >= 0 ? root.easingOverride
            : root.bezierOverride.length > 0 ? Easing.BezierSpline
            : root.palette.easingType(root.role)
        easing.bezierCurve: root.bezierOverride
    }
}
