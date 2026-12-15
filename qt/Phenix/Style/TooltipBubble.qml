import QtQuick
import "Paint.js" as Paint

Rectangle {
    id: root

    property string title: ""
    property string detail: ""
    property Component contentComponent
    // Transient hosts can reparent the bubble to an overlay or another window.
    property Item paletteAnchor
    property Tones fallbackTones: PhenixConfig.tones
    property Tones tones: Paint.scopeSurface(paletteAnchor ?? root)?.tones ?? fallbackTones
    property color accent: tones.text
    property color mutedText: {
        const preferred = Paint.over(tones.mutedText, color)
        return Paint.contrast(preferred, color) >= 4.5 ? preferred : Paint.foreground(tones.text, color)
    }
    readonly property color titleInk: {
        return Paint.contrast(Paint.over(accent, color), color) >= 4.5
            ? accent : Paint.foreground(tones.text, color)
    }
    property real corner: Math.min(PhenixConfig.baseRadius, 2 * PhenixConfig.spacingUnit)
    property int paddingX: PhenixConfig.layout.sm
    property int paddingY: PhenixConfig.layout.xs
    property int lineGap: PhenixConfig.layout.xxs
    property int maximumWidth: 288
    readonly property int horizontalPadding: paddingX
    readonly property int verticalPadding: paddingY
    readonly property int contentHeightLimit: 104
    readonly property real naturalWidth: Math.max(titleMetrics.width,
        decoration.item ? decoration.item.implicitWidth : detailMetrics.width)

    implicitWidth: Math.ceil(Math.min(maximumWidth, naturalWidth + 2 * horizontalPadding))
    implicitHeight: Math.ceil(labels.implicitHeight + 2 * verticalPadding)
    color: tones.card
    border.width: 1
    border.color: tones.groove
    radius: corner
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
        spacing: root.lineGap

        Text {
            id: heading
            width: parent.width
            visible: text !== ""
            text: root.title
            textFormat: Text.PlainText
            color: root.titleInk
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
            color: root.title === "" ? Paint.foreground(root.tones.text, root.color) : root.mutedText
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
