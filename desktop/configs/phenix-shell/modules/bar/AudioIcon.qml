import QtQuick
import qs.components
import qs.services

StatusIcon {
    id: root

    statusGlyph: AudioService.outputMuted || !AudioService.defaultSink || AudioService.outputVolume <= 0
        ? "volume-off" : AudioService.outputVolume < 34 ? "volume-low"
        : AudioService.outputVolume < 67 ? "volume-medium" : "volume-high"
    label: qsTr("Audio")
    iconName: AudioService.outputIconName

    hoverStatus: !AudioService.defaultSink ? qsTr("No output device")
        : (AudioService.outputMuted ? qsTr("Muted · %1%").arg(AudioService.outputVolume)
            : qsTr("Volume: %1%").arg(AudioService.outputVolume))
            + "\n" + AudioService.outputDeviceName
    toolTipContent: AudioService.defaultSink && !AudioService.outputMuted ? volumeSummary : null
    Component {
        id: volumeSummary
        TooltipGauge {
            objectName: "audioTooltipContent"
            percent: AudioService.outputVolume
            label: qsTr("Volume · %1").arg(AudioService.outputDeviceName)
            accent: AudioService.outputVolume > 100 ? Config.styling.warning : Config.colors.blue
        }
    }

    tabName: "audio"
}
