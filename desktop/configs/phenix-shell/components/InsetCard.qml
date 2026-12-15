import QtQuick
import qs.animations as Animations
import qs.services

PanelSurface {
    id: root

    contentInset: Config.spacing.rowContentGap
    color: Config.controlTones.controlPaint(Config.controlTones.card, false,
        hover.hovered, false, enabled, true)

    Animations.StateColorBehavior on color {}
    HoverHandler { id: hover }
}
