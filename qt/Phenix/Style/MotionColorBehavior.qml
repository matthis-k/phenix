import QtQuick

Behavior {
    id: root

    property MotionPalette palette: PhenixConfig.motion
    property int role: MotionPalette.Feedback

    ColorAnimation {
        duration: root.palette.duration(root.role)
        easing.type: root.palette.easingType(root.role)
    }
}
