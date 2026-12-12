import QtQuick
import qs.services

Rectangle {
    id: root

    property string title: ""
    property string detail: ""
    property Component contentComponent
    property color accent: Config.styling.text0
    property int maximumWidth: 288
    readonly property int horizontalPadding: Config.spacing.sm
    readonly property int verticalPadding: Config.spacing.xs
    readonly property int contentHeightLimit: 104
    readonly property real naturalWidth: Math.max(titleMetrics.width,
        decoration.item ? decoration.item.implicitWidth : detailMetrics.width)

    implicitWidth: Math.ceil(Math.min(maximumWidth, naturalWidth + 2 * horizontalPadding))
    implicitHeight: Math.ceil(labels.implicitHeight + 2 * verticalPadding)
    color: Config.styling.bg2
    border.width: 1
    border.color: Config.styling.bg5
    radius: Math.min(Config.styling.shapeRadius, 8)
    clip: true
    enabled: false
    // The accessible description lives on the owning control, not on this decoration.
    Accessible.ignored: true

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

    Column {
        id: labels
        x: root.horizontalPadding
        y: root.verticalPadding
        width: Math.max(0, root.width - 2 * root.horizontalPadding)
        spacing: Config.spacing.xxs

        Text {
            id: heading
            width: parent.width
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
            width: parent.width
            visible: !decoration.item && text !== ""
            text: root.detail
            textFormat: Text.PlainText
            color: root.title === "" ? Config.styling.text0 : Config.styling.text1
            font.pixelSize: 12
            wrapMode: Text.Wrap
            maximumLineCount: 2
            elide: Text.ElideRight
        }

        Loader {
            id: decoration
            width: parent.width
            height: Math.min(root.contentHeightLimit, Math.max(0, item?.implicitHeight ?? 0))
            active: root.contentComponent !== null
            visible: !!item
            enabled: false
            clip: true
            sourceComponent: root.contentComponent
        }
    }
}
