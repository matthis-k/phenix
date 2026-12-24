import QtQuick
import qs.services

SliderValueEntry {
    id: root

    property bool muted: false
    property string unavailableText: qsTr("–")
    property color accentColor: Config.styling.text2

    readonly property var localTones: slider.tones !== Config.controlTones ? slider.tones : null

    adjustmentTarget: slider.adjustmentTarget
    displayText: readingAvailable
        ? Math.round(slider.value).toLocaleString(Qt.locale(), "f", 0) + unitSuffix
        : unavailableText
    enabled: slider.enabled && readingAvailable
    ink: {
        if (muted) return accentColor;
        if (localTones) return enabled ? localTones.text : localTones.mutedText;
        return enabled ? Config.styling.text1 : Config.styling.text2;
    }
    onValueEntered: value => slider.committed(value)
}
