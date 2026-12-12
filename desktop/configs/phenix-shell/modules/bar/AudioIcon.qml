import QtQuick
import Quickshell
import qs.services

StatusIcon {
    id: root

    label: qsTr("Audio")
    iconName: AudioService.outputIconName
    iconColor: AudioService.outputIconColor

    hoverStatus: !AudioService.defaultSink ? qsTr("No output device")
        : (AudioService.outputMuted ? qsTr("Muted · %1%").arg(AudioService.outputVolume)
            : qsTr("Volume: %1%").arg(AudioService.outputVolume))
            + "\n" + AudioService.outputDeviceName
    tabName: "audio"
}
