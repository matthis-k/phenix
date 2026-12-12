import QtQuick
import QtQuick.Layouts
import qs.services

RowLayout {
    id: root

    required property real percent
    required property string label
    property string valueText: qsTr("%1%").arg(Math.round(percent))
    property color accent: Config.styling.primaryAccent

    spacing: Config.spacing.xs

    UsageArc {
        Layout.preferredWidth: 26
        Layout.preferredHeight: 26
        percent: root.percent
        accentColor: root.accent
        strokeWidth: 3
    }

    ColumnLayout {
        Layout.fillWidth: true
        Layout.minimumWidth: 0
        spacing: 1

        Text {
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            text: root.label
            textFormat: Text.PlainText
            color: Config.styling.text2
            font.pixelSize: 10
            elide: Text.ElideRight
        }

        Text {
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            text: root.valueText
            textFormat: Text.PlainText
            color: Config.styling.text0
            font.bold: true
            font.pixelSize: 14
            elide: Text.ElideRight
        }

    }
}
