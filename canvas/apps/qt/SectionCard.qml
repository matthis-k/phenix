pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

// Presentation only: callers supply theme roles, content, and optional actions.
Rectangle {
    id: card
    required property string heading
    required property color ink
    required property color divider
    property Component headerAction
    property int inset: 8
    default property alias content: body.data

    implicitHeight: stack.implicitHeight + 2 * inset
    implicitWidth: stack.implicitWidth + 2 * inset
    radius: 12

    ColumnLayout {
        id: stack
        anchors.fill: parent
        anchors.margins: card.inset
        spacing: 8

        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: 4
            Layout.rightMargin: 4
            spacing: 8
            Label {
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                text: card.heading
                font.pixelSize: 15
                font.weight: Font.DemiBold
                color: card.ink
                elide: Text.ElideRight
            }
            Loader {
                active: card.headerAction !== null
                visible: active
                sourceComponent: card.headerAction
            }
        }
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 1
            color: card.divider
        }
        ColumnLayout {
            id: body
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 4
        }
    }
}
