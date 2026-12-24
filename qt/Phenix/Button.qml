import QtQuick
import QtQuick.Controls.impl
import QtQuick.Templates as T
import Phenix.Style as Style

T.Button {
    id: control
    readonly property bool phenixGroupMember: background?.isPhenixSurface ?? false
    ControlDesign { id: design; target: control; acceptsGrouping: true }

    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset,
                            implicitContentWidth + leftPadding + rightPadding)
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset,
                             implicitContentHeight + topPadding + bottomPadding)
    padding: design.unit * 2
    horizontalPadding: design.unit * 3
    spacing: design.unit * 2
    hoverEnabled: true

    contentItem: IconLabel {
        spacing: control.spacing
        mirrored: control.mirrored
        display: control.display
        icon: control.icon
        text: control.text
        font: control.font
        color: control.background?.foreground ?? design.tones.text
    }
    background: Style.Surface {
        implicitHeight: design.config.controlHeight
        implicitWidth: design.unit * 12
        tones: design.tones
        radius: design.radius
        cornerOf: design.concentric && !(Number.isFinite(design.radiusHint) && design.radiusHint >= 0) ? design.enclosing.surface : null
        inset: design.enclosing?.inset ?? -1
        anchors.margins: 0
        joinsLeft: false
        joinsRight: false
        joinsAbove: false
        joinsBelow: false
        exteriorSeams: design.corners
        stateAccent: design.accent
        surfaceColor: control.highlighted || design.accentHint ? design.accent : undefined
        border.width: control.visualFocus ? 1 : 0
        border.color: foreground
    }
}
