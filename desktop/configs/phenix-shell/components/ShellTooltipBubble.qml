import QtQuick
import QtQuick.Layouts
import qs.services

Rectangle {
    id: root

    property string title: ""
    property string detail: ""
    property color accent: Config.styling.text0
    property int maximumWidth: 288

    implicitWidth: Math.min(maximumWidth, Math.max(titleMetrics.width, detailMetrics.width) + 2 * Config.spacing.sm)
    implicitHeight: labels.implicitHeight + 2 * Config.spacing.xs
    color: Config.styling.bg2
    border.width: 1
    border.color: Config.styling.bg5
    radius: Math.min(Config.styling.shapeRadius, 8)
    enabled: false

    TextMetrics {
        id: titleMetrics
        text: root.title
        font: heading.font
    }

    TextMetrics {
        id: detailMetrics
        text: root.detail
        font: detail.font
    }

    ColumnLayout {
        id: labels
        anchors.fill: parent
        anchors.leftMargin: Config.spacing.sm
        anchors.rightMargin: Config.spacing.sm
        anchors.topMargin: Config.spacing.xs
        anchors.bottomMargin: Config.spacing.xs
        spacing: 2

        Text {
            id: heading
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            visible: text !== ""
            text: root.title
            textFormat: Text.PlainText
            color: root.accent
            font.pixelSize: 12
            font.bold: true
            elide: Text.ElideRight
        }

        Text {
            id: detail
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            text: root.detail
            textFormat: Text.PlainText
            color: root.title === "" ? Config.styling.text0 : Config.styling.text1
            font.pixelSize: 12
            wrapMode: Text.Wrap
            maximumLineCount: 3
            elide: Text.ElideRight
        }
    }
}
