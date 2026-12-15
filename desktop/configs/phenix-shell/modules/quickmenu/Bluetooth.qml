import QtQuick
import QtQuick.Layouts
import "../../services/domains" as Model

import qs.services
import qs.components
import "bluetooth"

DashboardPage {
    id: root
    required property Model.BluetoothDomain domain

    title: domain.pageTitle
    subtitle: domain.pageSubtitle
    accentColor: domain.accent
    readonly property bool canDiscover: domain.canDiscover
    // Scroll both groups together so expanded rows are never clipped by a sibling list.
    scrollable: true
    headerAccessory: Component {
        DomainToggleSwitch {
            objectName: "bluetoothRadioToggle"
            enabled: root.domain.switchAvailable
            Accessible.name: qsTr("Bluetooth")
            accentColor: root.accentColor
            observedChecked: root.domain.checked
            onChangeRequested: requested => root.domain.toggleRequested(requested)
        }
    }
    readonly property int contentWidth: width > 0 ? width : 320
    readonly property int rowHeight: 36
    readonly property int iconSlotWidth: 28
    readonly property int iconSize: 20
    readonly property int itemIconSize: 22
    readonly property int itemTextSize: 16
    readonly property int itemSubtextSize: 12
    readonly property int verticalPadding: Config.spacing.itemStack

    BluetoothInteractionState {
        id: interactionState
        devices: root.domain.devices
        deviceKeyFn: root.domain.deviceKey
    }
    readonly property var displayedDevices: interactionState.displayedDevices(root.domain.devices)
    readonly property var connectedDevices: displayedDevices.filter(device => !!device && device.connected)
    readonly property var otherDevices: displayedDevices.filter(device => !!device && !device.connected)
    readonly property bool interactiveDevicePresent: !interactionState.interactionLocked || displayedDevices.some(device => root.domain.deviceKey(device) === interactionState.interactiveDeviceKey)

    function ensureDiscovery() {
        if (root.visible) domain.discoverIfEmpty();
    }

    onVisibleChanged: root.ensureDiscovery()
    Component.onCompleted: root.ensureDiscovery()

    Connections {
        target: root.domain
        function onCheckedChanged() { root.ensureDiscovery(); }
    }

    onDisplayedDevicesChanged: {
        if (interactionState.expandedDeviceKey
                && !displayedDevices.some(device => root.domain.deviceKey(device) === interactionState.expandedDeviceKey))
            interactionState.expandedDeviceKey = "";
    }

    onInteractiveDevicePresentChanged: {
        if (!root.interactiveDevicePresent)
            interactionState.unlockInteraction();
    }

    BluetoothDeviceSection {

        inheritedDetailed: root.detailed
        domain: root.domain
        title: qsTr("Connected devices")
        visible: root.connectedDevices.length > 0 && root.domain.checked
        devices: root.connectedDevices
        interactionState: interactionState
        emptyText: "No connected Bluetooth devices"
        contentWidth: root.contentWidth
        rowHeight: root.rowHeight
        iconSlotWidth: root.iconSlotWidth
        itemIconSize: root.itemIconSize
        itemTextSize: root.itemTextSize
        itemSubtextSize: root.itemSubtextSize
        verticalPadding: root.verticalPadding
    }

    BluetoothDeviceSection {

        inheritedDetailed: root.detailed
        domain: root.domain
        title: qsTr("Other devices")
        devices: root.domain.checked ? root.otherDevices : []
        interactionState: interactionState
        emptyText: root.domain.emptyText
        contentWidth: root.contentWidth
        rowHeight: root.rowHeight
        iconSlotWidth: root.iconSlotWidth
        itemIconSize: root.itemIconSize
        itemTextSize: root.itemTextSize
        itemSubtextSize: root.itemSubtextSize
        verticalPadding: root.verticalPadding
        headerAccessory: Component {
            DashboardIconButton {
                objectName: "bluetoothDiscoveryButton"
                accessibleName: root.domain.scanning ? qsTr("Stop scanning") : qsTr("Scan for Bluetooth devices")
                enabled: root.canDiscover
                active: root.domain.scanning
                iconName: root.domain.scanning ? "process-stop-symbolic" : "view-refresh-symbolic"
                iconColor: root.accentColor
                fallbackIconName: "view-refresh-symbolic"
                onClicked: root.domain.scan(!root.domain.scanning)
            }
        }
    }
}
