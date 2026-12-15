import QtQuick
import QtQuick.Layouts

import qs.components

Item {
    id: root
    objectName: "audioDevice:" + entry.id

    required property var entry
    property bool isInput: false
    property int contentWidth: 360

    signal makeDefaultRequested
    signal muteRequested
    signal volumeRequested(real value)

    readonly property bool available: !!entry?.raw

    implicitWidth: root.contentWidth
    implicitHeight: deviceCard.implicitHeight

    AudioDeviceCard {
        id: deviceCard
        objectName: root.entry.default && !root.isInput ? "primaryAudioOutputCard" : ""
        anchors.fill: parent
        title: root.entry.name
        iconName: root.entry.iconName
        valueText: `${root.entry.volume}%`
        from: 0
        to: 100
        value: root.entry.volume
        stepSize: 1
        iconEnabled: root.available
        muted: root.entry.muted
        defaultActionAvailable: root.available && !root.entry.default
        onMakeDefaultRequested: root.makeDefaultRequested()
        sliderEnabled: !!root.entry && !root.entry.muted
        accentColor: root.entry.iconColor
        showDefaultBadge: root.entry.default
        onIconClicked: root.muteRequested()
        onValueModified: value => root.volumeRequested(value)
    }
}
