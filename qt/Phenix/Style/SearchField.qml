import QtQuick
import QtQuick.Controls.Basic as Controls

// A native TextField with defaults from the shared theme. Consumers own the
// query and decide what keys mean beyond ordinary editing.
Controls.TextField {
    id: field

    property Tones tones: PhenixConfig.tones
    property bool compact: false
    property int unit: PhenixConfig.spacingUnit
    property int controlHeight: PhenixConfig.controlHeight
    property Item cornerOf: null
    property real cornerRadius: PhenixConfig.baseRadius
    property color idleBorder: tones.paletteColors?.surface1 ?? tones.border

    color: tones.text
    placeholderTextColor: tones.paletteColors?.overlay1 ?? tones.mutedText
    selectedTextColor: tones.text
    selectionColor: Qt.alpha(tones.paletteColors?.overlay2 ?? tones.mutedText, 0.30)
    font.pixelSize: compact ? 14 : 18
    implicitHeight: controlHeight + unit * (compact ? 2 : 4)
    topPadding: compact ? unit : padding
    bottomPadding: topPadding
    Accessible.name: placeholderText

    background: Surface {
        cornerOf: field.cornerOf
        color: field.tones.card
        border.color: field.activeFocus ? field.tones.accent : field.idleBorder
        border.width: 1
        radius: field.cornerRadius
    }
}
