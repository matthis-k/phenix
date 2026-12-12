import QtQuick
import QtQuick.Layouts
import qs.services

ColumnLayout {
    id: root

    property string title: ""
    property string subtitle: ""
    property Component accessory: null
    property color dividerColor: Config.styling.bg3
    property bool showDivider: title !== "" || subtitle !== "" || accessory !== null

    spacing: Config.spacing.sectionContent

    SemanticRow {
        Layout.fillWidth: true
        visible: root.title !== "" || root.subtitle !== "" || root.accessory !== null
        group: SemanticRow.LabelAndAction

        SemanticColumn {
            Layout.fillWidth: true
            group: SemanticColumn.TextPair

            Text {
                id: titleLabel
                Layout.fillWidth: true
                visible: root.title !== ""
                text: root.title
                color: Config.styling.text0
                font.pixelSize: 22
                font.bold: true
                elide: Text.ElideRight
            }

            Text {
                Layout.fillWidth: true
                visible: root.subtitle !== ""
                text: root.subtitle
                color: Config.styling.text2
                font.pixelSize: 12
                wrapMode: Text.WordWrap
                maximumLineCount: 2
                elide: Text.ElideRight
            }
        }

        Loader {
            id: accessoryLoader
            active: root.accessory !== null
            visible: active
            sourceComponent: root.accessory
            Layout.preferredWidth: item ? item.implicitWidth : 0
            Layout.preferredHeight: item ? item.implicitHeight : 0
            Layout.alignment: Qt.AlignTop
        }
    }

    Rectangle {
        visible: root.showDivider
        Layout.fillWidth: true
        implicitHeight: 1
        color: root.dividerColor
    }
}
