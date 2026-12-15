import QtQuick
import QtQuick.Controls.Basic as Controls
import "../style/Phenix/Style" as UI

Controls.Button {
    id: control

    readonly property bool participatesInJoinedRow: true
    property bool joinsLeft: parent?.hasNeighbor?.(control, -1) ?? false
    property bool joinsRight: parent?.hasNeighbor?.(control, 1) ?? false

    required property var theme
    required property UI.Intent intent
    required property UI.SessionConfirmation coordinator
    property bool blocked: false
    readonly property string operation: intent.key
    readonly property color accent: intent.accent
    readonly property bool confirming: feedback.armed
    signal requested(string operation)

    implicitWidth: 44
    implicitHeight: 44
    text: intent.label
    visible: intent.visible
    enabled: feedback.available
    hoverEnabled: true
    padding: 0
    autoRepeat: false
    Keys.forwardTo: [feedback]
    Accessible.name: feedback.accessibleName
    Accessible.description: feedback.accessibleDescription
    readonly property string actionTooltip: feedback.tooltip

    UI.IntentBinding {
        id: feedback
        button: control
        intent: control.intent
        coordinator: control.coordinator
        blocked: control.blocked
        onRequested: operation => control.requested(operation)
    }

    contentItem: SessionActionIcon {
        objectName: "sessionActionGlyph"
        tint: control.accent
        iconName: feedback.displayIcon
        fallbackIconName: feedback.fallbackIcon
    }

    background: JoinedSurface {
        joinsLeft: control.joinsLeft
        joinsRight: control.joinsRight
        color: control.down ? control.theme.surface2 : (control.confirming || control.hovered) ? Qt.tint(control.theme.surface0, Qt.alpha(control.accent, 0.12)) : control.theme.surface0
        radius: control.theme.radius
        border.width: control.visualFocus ? 2 : 0
        border.color: control.accent

        Rectangle {
            anchors.top: parent.top
            anchors.horizontalCenter: parent.horizontalCenter
            width: parent.width - Math.min(20, parent.width / 4)
            height: 2
            radius: Math.min(control.theme.radius, height / 2)
            color: control.accent
            visible: control.confirming || control.down || control.hovered || control.visualFocus
        }
    }

    Controls.ToolTip {
        id: tooltip
        objectName: "lockPowerTooltip"
        // A locked session must never rely on a separate native popup surface.
        popupType: Controls.Popup.Item
        parent: control
        x: Math.round((control.width - width) / 2)
        y: -height - control.theme.unit * 2
        margins: control.theme.unit * 2

        onOpened: {
            const gap = control.theme.unit * 2;
            const surface = control.Window.window?.contentItem;
            if (surface && control.mapToItem(surface, 0, control.height).y + gap + height <= surface.height)
                y = control.height + gap;
            else
                y = -height - gap;
        }
        delay: 420
        padding: control.theme.unit * 2
        text: control.actionTooltip
        visible: control.visible && control.enabled && !control.down && (control.hovered || control.visualFocus)
        contentItem: Text {
            text: tooltip.text
            textFormat: Text.PlainText
            color: control.theme.text
            font.pixelSize: 12
        }
        background: Rectangle {
            radius: Math.max(0, control.theme.radius - control.theme.unit)
            color: control.theme.base
            border.color: control.theme.surface2
        }
    }
}
