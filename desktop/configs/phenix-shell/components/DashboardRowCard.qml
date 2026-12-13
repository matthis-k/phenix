import QtQuick
import QtQuick.Layouts
import qs.animations as Animations
import qs.services

Item {
    id: root

    required property DashboardListRow heading
    default property alias content: body.data

    implicitWidth: body.implicitWidth
    implicitHeight: body.implicitHeight

    // The header remains independently interactive; the surface spans all of its details.
    Binding {
        target: root.heading
        property: "paintSurface"
        value: false
    }

    Rectangle {
        anchors.fill: parent
        radius: Config.styling.shapeRadius
        color: root.heading.down ? root.heading.pressedBackgroundColor : root.heading.backgroundColor

        Animations.StateColorBehavior on color {}
    }

    Rectangle {
        anchors.fill: parent
        radius: Config.styling.shapeRadius
        color: root.heading.accentColor
        opacity: root.heading.active || root.heading.down || root.heading.visualFocus
            || (root.heading.fillOnHover && root.heading.hovered) ? root.heading.fillOpacity : 0

        Animations.StateColorBehavior on color {}
        Animations.NumberBehavior on opacity { duration: Config.motion.micro }
    }

    ColumnLayout {
        id: body
        width: root.width
        spacing: 0
    }
}
