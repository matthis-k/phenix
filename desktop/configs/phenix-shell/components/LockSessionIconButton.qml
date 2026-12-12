import QtQuick
import QtQuick.Controls.Basic as Controls

Controls.Button {
    id: control

    required property var theme
    required property color accent
    required property string iconName
    property string fallbackIconName: ""

    implicitWidth: 44
    implicitHeight: 44
    hoverEnabled: true
    padding: 0
    Accessible.name: text

    contentItem: SessionActionIcon {
        tint: control.accent
        iconName: control.iconName
        fallbackIconName: control.fallbackIconName
    }

    background: Rectangle {
        color: control.down ? control.theme.surface2 : control.hovered ? Qt.tint(control.theme.surface0, Qt.alpha(control.accent, 0.12)) : control.theme.surface0
        radius: control.theme.radius
        border.width: control.visualFocus ? 2 : 0
        border.color: control.accent

        Rectangle {
            anchors.top: parent.top
            anchors.horizontalCenter: parent.horizontalCenter
            width: parent.width - Math.min(20, parent.width / 4)
            height: 2
            radius: 1
            color: control.accent
            visible: control.down || control.hovered || control.visualFocus
        }
    }

    Controls.ToolTip {
        objectName: "lockPowerTooltip"
        // A locked session must never rely on a separate native popup surface.
        popupType: Controls.Popup.Item
        parent: control
        x: Math.round((control.width - width) / 2)
        y: -height - control.theme.unit * 2
        margins: 0

        onOpened: {
            const gap = control.theme.unit * 2;
            const surface = control.Window.window?.contentItem;
            if (surface && control.mapToItem(surface, 0, control.height).y + gap + height <= surface.height)
                y = control.height + gap;
            else
                y = -height - gap;
        }
        delay: 500
        padding: control.theme.unit * 2
        text: control.text
        visible: control.visible && control.enabled && !control.down && (control.hovered || control.visualFocus)
        contentItem: Text {
            text: control.text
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
