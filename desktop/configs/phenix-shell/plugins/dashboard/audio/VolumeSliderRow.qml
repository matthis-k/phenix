import QtQuick

import qs.services
import qs.components

Item {
    id: root

    signal muteRequested
    signal volumeRequested(real value)

    required property var entry
    property int sliderHeight: 24
    property int sliderWidth: 100
    property int iconSlotWidth: 28
    property int iconTextGap: 10
    property int iconSize: 20

    readonly property int volume: root.entry ? root.entry.volume : 0

    implicitWidth: root.sliderWidth + root.iconSlotWidth + root.iconTextGap + 42
    implicitHeight: root.sliderHeight

    AudioLevelSlider {
        anchors.fill: parent
        iconName: root.entry?.levelIconName ?? (root.entry?.muted ? "audio-volume-muted-symbolic" : "audio-volume-high-symbolic")
        iconAccessibleName: root.entry?.muted ? qsTr("Unmute %1").arg(root.entry.name)
            : qsTr("Mute %1").arg(root.entry?.name ?? "")
        muted: !!root.entry?.muted
        valueText: `${root.volume}%`
        from: 0
        to: 100
        value: root.volume
        stepSize: 1
        enabled: !!root.entry
        accentColor: root.entry?.iconColor ?? Config.styling.text1
        iconSize: root.iconSize
        onIconClicked: root.muteRequested()
        onValueModified: value => root.volumeRequested(value)
    }
}
