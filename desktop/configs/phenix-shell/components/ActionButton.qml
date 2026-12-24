import QtQuick
import Phenix.Style as Style

import qs.animations as Animations
import qs.services

InteractiveButton {
    id: control

    property bool joinsAbove: parent?.hasVerticalNeighbor?.(control, -1) ?? false
    property bool joinsBelow: parent?.hasVerticalNeighbor?.(control, 1) ?? false
    readonly property bool participatesInJoinedRow: true
    property bool joinsLeft: parent?.hasNeighbor?.(control, -1) ?? false
    property bool joinsRight: parent?.hasNeighbor?.(control, 1) ?? false

    enum Treatment { Quiet, Outlined, Tonal }
    property int treatment: ActionButton.Quiet
    readonly property Item actionParentSurface: distinctAction ? Style.Paint.enclosingSurface(control) : null
    readonly property var actionTones: actionParentSurface?.tones ?? Config.controlTones
    property color actionSurface: actionParentSurface?.contentBackdrop ?? actionTones.card
    property color actionTint: treatment === ActionButton.Tonal ? accentColor : actionTones.text
    readonly property bool distinctAction: treatment !== ActionButton.Quiet
    readonly property color actionLabelColor: distinctAction
        ? (enabled ? actionTones.actionInk(actionTones.text, stateFill) : actionTones.mutedText)
        : Config.styling.text0

    property bool active: false
    property bool fillOnHover: true
    property bool indicatorOnHover: !distinctAction
    property color accentColor: distinctAction && actionTones !== Config.controlTones
        ? actionTones.accent : Config.styling.activeIndicator
    property color backgroundColor: distinctAction
        ? actionTones.actionFill(actionSurface, actionTint, enabled && treatment === ActionButton.Tonal)
        : Config.controlTones.control
    property var pressedBackgroundColor
    readonly property bool opaqueFill: backgroundColor.a > 0
    readonly property color stateFill: down && pressedBackgroundColor !== undefined
        ? pressedBackgroundColor
        : !opaqueFill ? (down ? Config.controlTones.groove : backgroundColor)
        : actionTones.controlPaint(backgroundColor, false,
            fillOnHover && hovered, down, enabled, true)
    property color borderColor: distinctAction
        ? Qt.alpha(actionTones.actionOutline(actionSurface, actionTint), enabled ? 1 : 0.40)
        : "transparent"
    property color focusBorderColor: distinctAction && actionTones !== Config.controlTones
        ? actionTones.accent : Config.styling.primaryAccent
    property int borderWidth: distinctAction ? 1 : 0

    property int highlightSide: ActiveIndicator.Side.Top
    property int highlightAnimationMode: ActiveIndicator.AnimationMode.GrowAll
    property real highlightThickness: (highlightSide === ActiveIndicator.Side.Top || highlightSide === ActiveIndicator.Side.Bottom)
        ? height * 0.1
        : width * 0.1
    property bool roundedHighlight: false
    // A non-negative local radius explicitly replaces the inherited rule.
    property real surfaceRadius: -1
    property Item enclosingSurface: parent?.cornerOf ?? parent?.cornerContext
        ?? (anchors.fill?.isPhenixSurface ? anchors.fill : null)
    anchors.margins: anchors.fill && anchors.fill === enclosingSurface
        ? enclosingSurface.contentInset : 0
    readonly property var paintedCorners: chrome.paintRadii
    property bool paintSurface: true
    property real fillOpacity: Config.behaviour.hoverBgOpacity

    implicitHeight: Math.max(implicitContentHeight, Config.controlMetrics.hitHeight)
    padding: 0
    leftPadding: 0
    rightPadding: 0
    topPadding: 0
    bottomPadding: 0

    contentItem: SemanticLabel {
        role: SemanticLabel.Action
        color: control.actionLabelColor
        text: control.text
        elide: Text.ElideRight
        horizontalAlignment: Text.AlignHCenter
        verticalAlignment: Text.AlignVCenter
    }

    JoinedSurface {
        id: chrome
        cornerOf: control.surfaceRadius >= 0 ? null : control.enclosingSurface
        joinsAbove: control.joinsAbove
        joinsBelow: control.joinsBelow
        joinsLeft: control.joinsLeft
        joinsRight: control.joinsRight
        anchors.fill: parent
        z: -1
        clip: true
        color: control.paintSurface ? control.stateFill : "transparent"
        border.width: control.visualFocus ? Math.max(2, control.borderWidth) : control.borderWidth
        border.color: control.visualFocus
            ? Style.Paint.focusInk(control.focusBorderColor, paintedBackground, control.actionTones.text)
            : control.borderColor
        radius: control.surfaceRadius >= 0 ? control.surfaceRadius : Config.styling.shapeRadius

        Animations.StateColorBehavior on color {
            duration: Config.motion.micro
        }

        Animations.StateColorBehavior on border.color {
            duration: Config.motion.micro
        }

        ActiveIndicator {
            anchors.fill: parent
            side: control.highlightSide
            animationMode: control.highlightAnimationMode
            duration: Config.motion.micro
            thickness: control.highlightThickness
            color: control.accentColor
            bgOpacity: control.paintSurface ? control.fillOpacity : 0
            // Item.clip clips to a rectangle, not the parent Rectangle's radius.
            backgroundRadius: Math.max(...control.paintedCorners)
            backgroundCorners: control.paintedCorners
            markerShapeRadius: Math.min(chrome.radius, chrome.capRadius)
            joinsAbove: control.joinsAbove
            joinsBelow: control.joinsBelow
            joinsLeft: control.joinsLeft
            joinsRight: control.joinsRight
            markerInset: control.roundedHighlight ? Config.spacing.xxs : 0
            bgActive: (!control.opaqueFill && (control.down || (control.fillOnHover && control.hovered)))
                || control.visualFocus
                || control.active
            active: control.down
                || control.active
                || control.visualFocus
                || (control.indicatorOnHover && control.hovered)
        }
    }
}
