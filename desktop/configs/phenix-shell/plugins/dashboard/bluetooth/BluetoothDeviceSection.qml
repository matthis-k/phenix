import QtQuick
import QtQuick.Layouts
import "../../../services/domains" as Model

import qs.services
import qs.components

DashboardSection {
    id: root
    required property Model.BluetoothDomain domain
    property var devices: []
    property QtObject interactionState: null
    property string emptyText: qsTr("No Bluetooth devices")
    property int contentWidth: 320
    property int rowHeight: 36
    property int iconSlotWidth: 28
    property int itemIconSize: 22
    property int itemTextSize: 16
    property int itemSubtextSize: 12
    property int verticalPadding: Config.spacing.itemStack

    // The layout measures each expanded card directly, rather than clipping
    // interactive details to the list animation's transitional height.
    SnapshotListModel {
        id: deviceRows
        items: root.devices.map(device => ({ key: root.domain.deviceKey(device), device }))
    }

    Repeater {
        model: deviceRows.model

        delegate: BluetoothDeviceRow {
            required property var payload
            Layout.fillWidth: true
            device: payload?.device
            forcedDetailed: root.detailed
            presentation: root.domain.describeDevice(device)
            onActivateRequested: root.domain.activateDevice(device)
            onTrustRequested: root.domain.toggleTrusted(device)
            onForgetRequested: root.domain.forgetDevice(device)
            interactionState: root.interactionState
            contentWidth: root.contentWidth
            rowHeight: root.rowHeight
            iconSlotWidth: root.iconSlotWidth
            itemIconSize: root.itemIconSize
            itemTextSize: root.itemTextSize
            itemSubtextSize: root.itemSubtextSize
            verticalPadding: root.verticalPadding
        }
    }

    Text {
        visible: root.devices.length === 0 && root.emptyText !== ""
        text: root.emptyText
        color: Config.styling.text2
        font.pixelSize: 12
    }
}
