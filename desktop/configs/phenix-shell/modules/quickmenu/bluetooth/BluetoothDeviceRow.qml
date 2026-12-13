import QtQuick
import QtQuick.Layouts

import qs.animations as Animations
import qs.services
import qs.components

DashboardRowCard {
    id: root
    heading: header

    required property var device
    property QtObject interactionState: null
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

    readonly property bool hasDevice: !!root.device
    readonly property string rowKey: root.interactionState && root.device
        ? String(root.interactionState.deviceKey(root.device) || "")
        : ""
    readonly property bool interactionExpanded: root.interactionState && root.rowKey !== ""
        ? root.interactionState.interactiveDeviceKey === root.rowKey
        : false
    readonly property bool forcedDetailed: DashboardPresentation.detailed
    readonly property bool localDetailed: root.interactionState && root.hasDevice
        ? root.interactionState.detailsExpandedFor(root.device)
        : false
    readonly property bool detailed: root.forcedDetailed || root.localDetailed
    readonly property bool detailExpanded: root.interactionExpanded || root.detailed
    readonly property bool isConnecting: root.hasDevice
        && BluetoothService.deviceStatusLabel(root.device) === "Connecting"
    readonly property bool isDisconnecting: root.hasDevice
        && BluetoothService.deviceStatusLabel(root.device) === "Disconnecting"
    readonly property bool isPairing: root.hasDevice && !!root.device.pairing

    implicitWidth: root.contentWidth
    height: implicitHeight

    onHasDeviceChanged: {
        if (!root.hasDevice && root.interactionExpanded && root.interactionState)
            root.interactionState.unlockInteraction();
    }

    function toggleLocalDetails() {
        if (root.forcedDetailed)
            return;
        if (root.interactionState && root.hasDevice)
            root.interactionState.toggleDetailsFor(root.device);
    }

    DashboardListRow {
        id: header
        minimumRowHeight: root.rowHeight
        active: root.hasDevice && root.device.connected
        accentColor: root.hasDevice && root.device.connected
            ? Config.colors.blue
            : Config.styling.bluetooth
        fillOpacity: root.hasDevice && root.device.connected
            ? 0.12
            : Config.behaviour.hoverBgOpacity
        iconName: root.hasDevice ? root.device.icon : "bluetooth-symbolic"
        fallbackIconName: "bluetooth-symbolic"
        iconColor: root.hasDevice && root.device.connected
            ? Config.colors.blue
            : Config.styling.text0
        title: root.hasDevice
            ? BluetoothService.displayName(root.device)
            : qsTr("Unavailable")
        subtitle: root.hasDevice
            ? (root.detailed
                ? [BluetoothService.deviceTypeLabel(root.device), root.device.batteryAvailable
                    ? BluetoothService.batteryLabel(root.device) : ""].filter(Boolean).join(" · ")
                : (root.device.connected && root.device.batteryAvailable
                    ? BluetoothService.batteryLabel(root.device) : ""))
            : qsTr("Device unavailable")
        status: root.hasDevice
            ? root.device.connected
                ? qsTr("Connected")
                : root.isConnecting
                    ? qsTr("Connecting")
                    : root.isDisconnecting
                        ? qsTr("Disconnecting")
                        : root.isPairing
                            ? qsTr("Pairing")
                            : root.device.paired
                                ? qsTr("Paired")
                                : qsTr("Available")
            : qsTr("Unavailable")
        statusColor: root.hasDevice && root.device.connected
            ? Config.colors.blue
            : root.isConnecting || root.isDisconnecting || root.isPairing
                ? Config.colors.yellow
                : Config.styling.text1
        iconSlotWidth: root.iconSlotWidth
        iconSize: root.itemIconSize
        titleSize: root.itemTextSize
        subtitleSize: root.itemSubtextSize
        horizontalPadding: root.horizontalPadding
        verticalPadding: root.verticalPadding
        contentSpacing: root.iconTextGap
        accessory: Component {
            DashboardDetailToggle {
                detailed: root.detailed
                forcedDetailed: root.forcedDetailed
                localDetailed: root.localDetailed
                subject: root.hasDevice
                    ? BluetoothService.displayName(root.device)
                    : qsTr("Bluetooth device")
                onToggleRequested: root.toggleLocalDetails()
            }
        }

        onClicked: {
            if (root.interactionExpanded && root.interactionState)
                root.interactionState.unlockInteraction();
            else if (root.hasDevice && root.interactionState)
                root.interactionState.lockInteractionFor(root.device);
        }
    }

    Expander {
        id: details
        Layout.fillWidth: true
        expanded: root.detailExpanded
        slideDistance: Config.spacing.sm

        ColumnLayout {
            width: parent.width
            height: implicitHeight
            spacing: Config.spacing.xxs

            Text {
                Layout.fillWidth: true
                Layout.leftMargin: root.horizontalPadding
                Layout.rightMargin: root.horizontalPadding
                Layout.topMargin: root.horizontalPadding
                Layout.bottomMargin: root.interactionExpanded ? 0 : root.horizontalPadding
                visible: root.detailed && root.hasDevice
                text: {
                    if (!root.hasDevice)
                        return "";
                    const device = root.device;
                    const flags = [
                        device.connected && device.paired ? qsTr("Paired") : "",
                        device.bonded ? qsTr("Bonded") : "",
                        device.trusted ? qsTr("Trusted") : "",
                        device.wakeAllowed ? qsTr("Wake allowed") : "",
                        device.blocked ? qsTr("Blocked") : ""
                    ].filter(Boolean);
                    return [
                        device.address ? qsTr("Address: %1").arg(device.address) : "",
                        device.adapter ? qsTr("Adapter: %1").arg(device.adapter.name || device.adapter.adapterId) : "",
                        flags.join(" · ")
                    ].filter(Boolean).join("\n");
                }
                color: Config.styling.text2
                font.pixelSize: 12
                wrapMode: Text.Wrap
            }

            RowLayout {
                Layout.fillWidth: true
                Layout.leftMargin: root.horizontalPadding
                Layout.rightMargin: root.horizontalPadding
                Layout.topMargin: root.detailed ? 0 : root.horizontalPadding
                Layout.bottomMargin: root.horizontalPadding
                Layout.preferredHeight: 32
                visible: root.interactionExpanded
                spacing: root.itemSpacing

                SmallButton {
                    Layout.fillWidth: true
                    text: root.hasDevice && root.device.connected
                        ? qsTr("Disconnect")
                        : root.hasDevice && !root.device.paired
                            ? (root.device.pairing ? qsTr("Cancel Pair") : qsTr("Pair"))
                            : qsTr("Connect")
                    onClicked: {
                        if (!root.hasDevice) {
                            if (root.interactionState)
                                root.interactionState.unlockInteraction();
                            return;
                        }

                        if (root.device.connected)
                            BluetoothService.disconnectDevice(root.device);
                        else if (!root.device.paired)
                            BluetoothService.pairOrCancelDevice(root.device);
                        else
                            BluetoothService.connectDevice(root.device);
                    }
                }

                SmallButton {
                    visible: root.detailed
                        && root.hasDevice
                        && (root.device.paired || root.device.bonded || root.device.trusted)
                    text: root.hasDevice && root.device.trusted
                        ? qsTr("Untrust")
                        : qsTr("Trust")
                    onClicked: {
                        if (root.hasDevice)
                            BluetoothService.toggleTrusted(root.device);
                    }
                }

                ConfirmSmallButton {
                    visible: root.detailed
                        && root.hasDevice
                        && (root.device.paired || root.device.bonded)
                    text: qsTr("Forget")
                    confirmText: qsTr("Confirm forget")
                    onConfirmed: {
                        if (!root.hasDevice) {
                            if (root.interactionState)
                                root.interactionState.unlockInteraction();
                            return;
                        }

                        BluetoothService.forgetDevice(root.device);
                        if (root.interactionState)
                            root.interactionState.unlockInteraction();
                    }
                }
            }
        }
    }
}
