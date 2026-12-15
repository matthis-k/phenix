import QtQuick
import QtQuick.Layouts
import qs.services
import "../style/Phenix/Style" as Style

PanelSurface {
    id: root

    color: root.heading.stateFill
    Style.MotionColorBehavior on color { palette: Config.motion.palette }

    contentBackdrop: Qt.tint(paintedBackground, Qt.alpha(heading.accentColor, stateLayer.opacity))

    required property DashboardListRow heading
    default property alias content: body.data

    // The row is a second clip boundary for scaled vector glyphs during
    // disclosure; no detail can be painted over a succeeding card.
    clip: true
    implicitWidth: body.implicitWidth
    implicitHeight: body.implicitHeight

    // The header remains independently interactive; the surface spans all of its details.
    Binding {
        target: root.heading
        property: "paintSurface"
        value: false
    }

    PanelSurface {
        id: stateLayer
        anchors.fill: parent
        color: root.heading.accentColor
        opacity: root.heading.active || root.heading.visualFocus
            || (!root.heading.opaqueFill && (root.heading.down || (root.heading.fillOnHover && root.heading.hovered)))
            ? root.heading.fillOpacity : 0

        Style.MotionColorBehavior on color { palette: Config.motion.palette }
        Style.MotionNumberBehavior on opacity { palette: Config.motion.palette; role: Style.MotionPalette.Feedback }
    }

    SemanticColumn {
        id: body
        width: root.width
        group: SemanticColumn.Flush
    }
}
