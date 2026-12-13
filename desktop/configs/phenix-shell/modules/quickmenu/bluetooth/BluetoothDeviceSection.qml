import QtQuick
import QtQuick.Layouts

import qs.services
import qs.components

DashboardSection {
    id: root

    property var devices: []
    property QtObject interactionState: null
    property string emptyText: qsTr("No Bluetooth devices")
    property int contentWidth: 320
    property int itemSpacing: Config.spacing.itemStack
    property int rowHeight: 36
    property int iconSlotWidth: 28
    property int itemIconSize: 22
    property int itemTextSize: 16
    property int itemSubtextSize: 12
    property int iconTextGap: Config.spacing.rowContentGap
    property int horizontalPadding: Config.spacing.rowInset
    property int verticalPadding: Config.spacing.itemStack

    // The layout measures each expanded card directly, rather than clipping
    // interactive details to the list animation's transitional height.
    Repeater {
        model: root.devices

        delegate: BluetoothDeviceRow {
            required property var modelData
            Layout.fillWidth: true
            device: modelData
            interactionState: root.interactionState
            contentWidth: root.contentWidth
            itemSpacing: root.itemSpacing
            rowHeight: root.rowHeight
            iconSlotWidth: root.iconSlotWidth
            itemIconSize: root.itemIconSize
            itemTextSize: root.itemTextSize
            itemSubtextSize: root.itemSubtextSize
            iconTextGap: root.iconTextGap
            horizontalPadding: root.horizontalPadding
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
