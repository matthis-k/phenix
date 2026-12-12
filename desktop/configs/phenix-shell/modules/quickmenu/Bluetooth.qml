import QtQuick
import QtQuick.Layouts

import qs.services
import qs.components
import "bluetooth"

DashboardPage {
    id: root

    title: qsTr("Bluetooth")
    subtitle: !BluetoothService.available ? qsTr("Bluetooth unavailable")
        : BluetoothService.blocked ? qsTr("Bluetooth is blocked")
        : !BluetoothService.enabled ? qsTr("Bluetooth is off")
        : BluetoothService.scanning ? qsTr("Scanning…")
        : BluetoothService.connectedCount > 0
            ? qsTr("%n device(s) connected", "", BluetoothService.connectedCount)
            : qsTr("No devices connected")
    accentRole: "bluetooth"
    readonly property bool canDiscover: BluetoothService.available && BluetoothService.enabled && !BluetoothService.blocked
    fillHeight: canDiscover
    headerAccessory: Component {
        DashboardToggleSwitch {
            objectName: "bluetoothRadioToggle"
            enabled: BluetoothService.available && !BluetoothService.blocked
            Accessible.name: qsTr("Bluetooth")
            accentColor: root.accentColor
            checked: BluetoothService.enabled
            onToggled: BluetoothService.setAdapterEnabled(checked)
        }
    }

    readonly property int contentWidth: width > 0 ? width : 320
    readonly property int itemSpacing: Config.spacing.itemStack
    readonly property int rowHeight: 36
    readonly property int iconSlotWidth: 28
    readonly property int iconSize: 20
    readonly property int itemIconSize: 22
    readonly property int itemTextSize: 16
    readonly property int itemSubtextSize: 12
    readonly property int iconTextGap: Config.spacing.rowContentGap
    readonly property int horizontalPadding: Config.spacing.rowInset
    readonly property int verticalPadding: Config.spacing.itemStack

    BluetoothInteractionState {
        id: interactionState
        devices: BluetoothService.devices
    }

    readonly property var displayedDevices: interactionState.displayedDevices(BluetoothService.devices)
    readonly property var connectedDevices: displayedDevices.filter(device => !!device && device.connected)
    readonly property var otherDevices: displayedDevices.filter(device => !!device && !device.connected)
    readonly property bool interactiveDevicePresent: !interactionState.interactionLocked || displayedDevices.some(device => BluetoothService.deviceKey(device) === interactionState.interactiveDeviceKey)

    function ensureDiscovery() {
        if (root.visible
                && root.canDiscover
                && !BluetoothService.scanning
                && BluetoothService.devices.length === 0)
            BluetoothService.scan(true);
    }

    onVisibleChanged: root.ensureDiscovery()
    Component.onCompleted: root.ensureDiscovery()

    Connections {
        target: BluetoothService
        function onEnabledChanged() { root.ensureDiscovery(); }
    }

    onDisplayedDevicesChanged: {
        if (interactionState.expandedDeviceKey
                && !displayedDevices.some(device => BluetoothService.deviceKey(device) === interactionState.expandedDeviceKey))
            interactionState.expandedDeviceKey = "";
    }

    onInteractiveDevicePresentChanged: {
        if (!root.interactiveDevicePresent)
            interactionState.unlockInteraction();
    }

    BluetoothDeviceSection {
        title: qsTr("Connected devices")
        visible: root.connectedDevices.length > 0 && BluetoothService.enabled
        devices: root.connectedDevices
        interactionState: interactionState
        emptyText: "No connected Bluetooth devices"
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

    BluetoothDeviceSection {
        Layout.fillHeight: root.canDiscover
        title: qsTr("Other devices")
        devices: BluetoothService.enabled ? root.otherDevices : []
        interactionState: interactionState
        emptyText: !BluetoothService.available ? qsTr("Connect a Bluetooth adapter to scan.")
            : BluetoothService.blocked ? qsTr("Unblock Bluetooth to scan.")
            : !BluetoothService.enabled ? qsTr("Turn on Bluetooth to scan.")
            : BluetoothService.scanning ? "" : qsTr("No Bluetooth devices found")
        scroll: root.canDiscover
        tabSwipeTarget: root.tabSwipeTarget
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
        headerAccessory: Component {
            DashboardIconButton {
                objectName: "bluetoothDiscoveryButton"
                accessibleName: BluetoothService.scanning ? qsTr("Stop scanning") : qsTr("Scan for Bluetooth devices")
                enabled: root.canDiscover
                active: BluetoothService.scanning
                iconName: BluetoothService.scanning ? "process-stop-symbolic" : "view-refresh-symbolic"
                iconColor: root.accentColor
                fallbackIconName: "view-refresh-symbolic"
                onClicked: BluetoothService.scan(!BluetoothService.scanning)
            }
        }
    }
}
