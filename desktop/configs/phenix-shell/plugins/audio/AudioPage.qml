pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts

import qs.services
import qs.components

DashboardPage {
    id: root
    required property AudioDomain domain

    title: domain.pageTitle
    accentColor: domain.accent
    function layoutReport() { return domain.playback.layoutReport(); }
    scrollable: true
    property string expandedStreamKey: ""
    readonly property int contentWidth: width > 0 ? width : 360
    readonly property int actionHeight: 32
    readonly property int iconSlotWidth: 28
    readonly property int iconSize: 20
    readonly property int itemIconSize: 22
    readonly property int itemTextSize: 14
    readonly property int itemSubtextSize: 12
    readonly property int sliderHeight: 28
    readonly property int sliderWidth: 100

    component DeviceSection: AudioDeviceSection {
        id: section
        required property var devices
        title: devices.title
        deviceCount: devices.entries.length
        entries: detailed ? devices.entries : devices.compactEntries
        emptyText: devices.emptyText
        contentWidth: root.contentWidth
        onMakeDefaultRequested: deviceId => root.domain.makeDefault(section.isInput, deviceId)
        onMuteRequested: deviceId => root.domain.toggleMute(deviceId)
        onVolumeRequested: (deviceId, value) => root.domain.setVolume(deviceId, value)
    }

    DeviceSection {

        inheritedDetailed: root.detailed
        objectName: "audioOutputSection"
        devices: root.domain.outputs
    }

    DeviceSection {

        inheritedDetailed: root.detailed
        devices: root.domain.inputs
        isInput: true
    }

    DashboardSection {

        inheritedDetailed: root.detailed
        Layout.fillWidth: true
        title: root.domain.playback.sectionTitle
        visible: root.domain.playback.entries.length > 0

        SnapshotListModel {
            id: players
            items: root.domain.playback.entries
        }

        Repeater {
            model: players.model

            delegate: MediaPlayerCard {
                required property var payload
                Layout.fillWidth: true
                playback: payload.playback ?? null
                monitoring: root.visible
            }
        }
    }

    DashboardSection {

        inheritedDetailed: root.detailed
        Layout.fillWidth: true
        title: root.domain.streamsTitle
        visible: root.domain.applicationStreams.length > 0

        SnapshotListModel {
            id: streams
            items: root.domain.applicationStreams
            keyOf: root.domain.streamKey
        }

        Repeater {
            model: streams.model

            delegate: AudioStreamRow {
                required property string key
                required property var payload
                Layout.fillWidth: true
                stream: payload
                routes: root.domain.routes
                observedRouteId: root.domain.selectedRouteId(payload)
                onOutputRequested: outputId => root.domain.moveStream(payload.id, outputId)
                onMuteRequested: root.domain.toggleMute(payload.id)
                onVolumeRequested: value => root.domain.setVolume(payload.id, value)
                contentWidth: root.contentWidth
                actionHeight: root.actionHeight
                iconSlotWidth: root.iconSlotWidth
                iconSize: root.iconSize
                itemIconSize: root.itemIconSize
                itemTextSize: root.itemTextSize
                itemSubtextSize: root.itemSubtextSize

                sliderHeight: root.sliderHeight
                sliderWidth: root.sliderWidth
                forcedDetailed: root.detailed
                localDetailed: root.expandedStreamKey === key
                onToggleDetailsRequested: {
                    root.expandedStreamKey = root.expandedStreamKey === key ? "" : key;
                }
            }
        }
    }
}
