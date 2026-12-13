import QtQuick
import QtQuick.Controls.Basic as Controls
import QtQuick.Shapes

PlainTextField {
    id: control

    property bool secret: true
    property real trailingControlWidth: 0
    readonly property bool revealing: secret && enabled && !readOnly && activeFocus
        && peek.visible && peek.pressed && peek.down

    // Keep the actual input in Password mode even while peeking. The overlay
    // is visual only, so peeking does not enable copying the password.
    echoMode: secret ? TextInput.Password : TextInput.Normal
    passwordMaskDelay: 0
    selectByMouse: !secret
    color: revealing ? "transparent" : theme.text
    selectedTextColor: revealing ? "transparent" : theme.crust
    selectionColor: revealing ? "transparent" : theme.blue
    rightPadding: secret || trailingControlWidth > 0
        ? Math.max(peek.width, trailingControlWidth) + theme.unit
        : theme.unit * 3

    Text {
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.leftMargin: control.leftPadding
        anchors.rightMargin: control.rightPadding
        anchors.verticalCenter: parent.verticalCenter
        visible: control.revealing
        text: visible ? control.text : ""
        textFormat: Text.PlainText
        font: control.font
        color: control.theme.text
        elide: Text.ElideLeft
        Accessible.ignored: true
    }

    Controls.ToolButton {
        id: peek
        objectName: "passwordPeek"
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        width: 44
        height: parent.height
        visible: control.secret && control.length > 0 && !control.readOnly
        enabled: control.enabled
        focusPolicy: Qt.NoFocus
        hoverEnabled: true
        Accessible.name: qsTr("Hold to reveal password")

        background: Rectangle {
            radius: Math.max(0, control.theme.radius - control.theme.unit)
            color: peek.hovered || peek.down ? control.theme.surface0 : "transparent"
        }

        contentItem: Item {
            Shape {
                anchors.centerIn: parent
                width: 24
                height: 24
                ShapePath {
                    strokeColor: peek.down ? control.theme.blue : control.theme.subtext1
                    fillColor: "transparent"
                    strokeWidth: 1.65
                    capStyle: ShapePath.RoundCap
                    joinStyle: ShapePath.RoundJoin
                    PathSvg {
                        path: "M2 12 Q6 5 12 5 Q18 5 22 12 Q18 19 12 19 Q6 19 2 12 Z M15 12 A3 3 0 1 1 9 12 A3 3 0 1 1 15 12"
                    }
                }
            }
        }
    }
}
