import QtQuick
import QtQuick.Controls.Basic as Controls
import QtQuick.Layouts

Surface {
    id: card

    property string heading: ""
    property color ink: tones.text
    property color divider: tones.groove
    property Component headerAction
    property real contentPadding: PhenixConfig.layout.sectionInset
    property real gap: PhenixConfig.layout.sectionContent
    default property alias content: body.data

    implicitHeight: stack.implicitHeight + 2 * contentPadding
    implicitWidth: stack.implicitWidth + 2 * contentPadding

    ColumnLayout {
        id: stack
        anchors.fill: parent
        anchors.margins: card.contentPadding
        spacing: card.gap

        RowLayout {
            visible: card.heading !== "" || headerAccessory.active
            Layout.fillWidth: true
            spacing: card.gap

            Controls.Label {
                textFormat: Text.PlainText
                visible: card.heading !== ""
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                text: card.heading
                font.pixelSize: 15
                font.weight: Font.DemiBold
                color: card.ink
                elide: Text.ElideRight
                Accessible.role: Accessible.Heading
            }
            Loader {
                id: headerAccessory
                active: card.headerAction !== null
                visible: active
                sourceComponent: card.headerAction
            }
        }
        Rectangle {
            visible: card.heading !== "" || headerAccessory.active
            Layout.fillWidth: true
            implicitHeight: 1
            color: card.divider
        }
        SemanticColumn {
            id: body
            Layout.fillWidth: true
            Layout.fillHeight: true
            group: SemanticColumn.Compact
        }
    }
}
