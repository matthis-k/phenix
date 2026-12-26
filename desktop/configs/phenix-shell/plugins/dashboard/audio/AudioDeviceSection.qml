import QtQuick
import QtQuick.Layouts

import qs.services
import qs.components

DashboardSection {
    id: root

    signal makeDefaultRequested(var deviceId)
    signal muteRequested(var deviceId)
    signal volumeRequested(var deviceId, real value)

    property var entries: []
    property bool isInput: false
    property string emptyText: qsTr("No devices found")
    property int contentWidth: 360

    property int deviceCount: entries.length
    showDetailToggle: deviceCount > 1
    Layout.fillWidth: true

    SnapshotListModel {
        id: devices
        items: root.entries
    }

    Repeater {
        model: devices.model

        delegate: AudioDeviceRow {
            required property var payload
            Layout.fillWidth: true
            entry: payload
            isInput: root.isInput
            contentWidth: root.contentWidth
            onMakeDefaultRequested: root.makeDefaultRequested(payload.id)
            onMuteRequested: root.muteRequested(payload.id)
            onVolumeRequested: value => root.volumeRequested(payload.id, value)
        }
    }

    Text {
        visible: root.entries.length === 0
        text: root.emptyText
        color: Config.styling.text2
        font.pixelSize: 12
    }
}
