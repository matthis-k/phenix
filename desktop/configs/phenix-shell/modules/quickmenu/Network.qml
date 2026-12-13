import QtQuick
import QtQuick.Layouts
import QtQuick.Controls.Basic
import Quickshell

import qs.services
import qs.components
import "network"

DashboardPage {
    id: root

    property bool vpnView: false
    readonly property bool showNetworkingSwitch: !NetworkService.networkingEnabled || root.detailed
    readonly property bool showWifi: !vpnView && NetworkService.networkingEnabled && NetworkService.wifiHardwareEnabled

    function closeLocalView() {
        if (!vpnView)
            return false;
        if (!vpnSection.dismissPickerLayer())
            vpnView = false;
        return true;
    }

    title: vpnView ? qsTr("NordVPN") : qsTr("Network")
    subtitle: {
        if (vpnView)
            return ""; // The VPN status/action row owns this state.
        if (!NetworkService.networkingEnabled)
            return qsTr("Networking is off");
        if (NetworkService.connecting)
            return NetworkService.currentOperationTarget
                ? qsTr("Connecting to %1…").arg(NetworkService.currentOperationTarget)
                : qsTr("Connecting…");
        if (NetworkService.currentOperationLastError)
            return qsTr("Last network action failed");
        if (NetworkService.connected && NetworkService.connectivity === "portal")
            return qsTr("Sign-in required");
        if (NetworkService.connected && NetworkService.connectivity === "limited")
            return qsTr("Limited connectivity");
        // A connected interface is already identified in Current connection.
        return NetworkService.connected ? "" : qsTr("No active connection");
    }
    accentRole: vpnView ? "vpn" : "wifi"
    fillHeight: showWifi && NetworkService.wifiEnabled && disconnectedNetworks.length > 0
    scrollable: !fillHeight
    headerAccessory: vpnView ? backButton : showNetworkingSwitch ? networkingToggle : null

    Component {
        id: networkingToggle
        SemanticRow {
            gapOverride: Config.spacing.textPair
            Text {
                text: qsTr("Networking")
                color: Config.styling.text1
                font.pixelSize: 12
                Layout.alignment: Qt.AlignVCenter
            }
            DashboardToggleSwitch {
                objectName: "networkMasterToggle"
                Accessible.name: qsTr("Networking")
                accentColor: root.accentColor
                checked: NetworkService.networkingEnabled
                onToggled: NetworkService.setNetworkingEnabled(checked)
            }
        }
    }

    Component {
        id: backButton
        SmallButton {
            objectName: "vpnBack"
            text: qsTr("Back")
            accessibleName: qsTr("Back to Networking")
            onClicked: root.vpnView = false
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
    readonly property int iconTextGap: Config.spacing.inlineGap
    readonly property int horizontalPadding: Config.spacing.rowInset
    readonly property int wifiRowVerticalPadding: 0

    property var shellScreenState: null
    readonly property string pendingWifiNetworkId: shellScreenState?.pendingWifiNetworkId ?? ""

    function consumeWifiTarget() {
        const id = pendingWifiNetworkId;
        if (!id)
            return;
        shellScreenState.pendingWifiNetworkId = "";
        const target = NetworkService.networks.find(item => item.id === id && !item.connected);
        if (!target)
            return;
        interactionState.lockInteractionFor(target, true);
        interactionState.interactiveShowPasswordInput = NetworkService.securityNeedsPsk(target.security);
        Qt.callLater(availableNetworks.revealFirstNetwork);
    }

    onPendingWifiNetworkIdChanged: Qt.callLater(consumeWifiTarget)
    Component.onCompleted: Qt.callLater(consumeWifiTarget)

    NetworkInteractionState {
        id: interactionState
        networks: NetworkService.networks
        networkKeyFn: NetworkService.networkKey
    }

    readonly property var displayedNetworks: interactionState.displayedNetworks(NetworkService.networks)
    readonly property var connectedNetworks: displayedNetworks.filter(network => network.connected)
    readonly property var disconnectedNetworks: displayedNetworks.filter(network => !network.connected)

    onDisplayedNetworksChanged: {
        if (interactionState.expandedNetworkKey
                && !displayedNetworks.some(network => interactionState.networkKey(network) === interactionState.expandedNetworkKey))
            interactionState.expandedNetworkKey = "";
        if (interactionState.interactiveNetworkKey
                && !displayedNetworks.some(network => interactionState.networkKey(network) === interactionState.interactiveNetworkKey))
            interactionState.unlockInteraction();
    }

    Connections {
        target: interactionState
        function onInteractiveNetworkKeyChanged() {
            if (interactionState.interactiveNetworkKey
                    && !NetworkService.networks.some(network => interactionState.networkKey(network) === interactionState.interactiveNetworkKey))
                interactionState.unlockInteraction();
        }
    }

    WifiSection {
        visible: !root.vpnView && NetworkService.networkingEnabled
            && (root.connectedNetworks.length > 0 || NetworkService.hasWiredConnection)
        Layout.fillWidth: true
        interactionState: interactionState
        connectedNetworks: root.connectedNetworks
        contentWidth: root.contentWidth
        itemSpacing: root.itemSpacing
        rowHeight: root.rowHeight
        iconSlotWidth: root.iconSlotWidth
        itemIconSize: root.itemIconSize
        itemTextSize: root.itemTextSize
        itemSubtextSize: root.itemSubtextSize
        iconTextGap: root.iconTextGap
        horizontalPadding: root.horizontalPadding
        verticalPadding: root.wifiRowVerticalPadding
    }

    DashboardListRow {
        objectName: "vpnOpenDetails"
        visible: !root.vpnView && (VpnService.available || VpnService.connected || VpnService.connecting)
        title: qsTr("NordVPN")
        subtitle: VpnService.connecting
            ? (VpnService.currentOperationTarget && VpnService.currentOperationTarget !== "fastest"
                ? qsTr("Connecting to %1…").arg(VpnService.currentOperationTarget.replace(/_/g, " "))
                : qsTr("Connecting…"))
            : VpnService.connected ? ([VpnService.city, VpnService.country].filter(Boolean).join(", ") || qsTr("Connected"))
            : VpnService.currentOperationLastError !== "" ? qsTr("Connection failed") : qsTr("Not connected")
        status: VpnService.connected && !VpnService.connecting && subtitle !== qsTr("Connected") ? qsTr("Connected") : ""
        statusColor: DashboardPresentation.accentFor("vpn")
        iconName: VpnService.iconName
        iconColor: VpnService.iconColor
        titleSize: 13
        subtitleSize: 12
        minimumRowHeight: 44
        backgroundColor: Config.styling.bg1
        accessibleName: qsTr("Open VPN settings")
        accessibleDescription: [status, subtitle].filter(Boolean).join(" · ")
        accessory: Component {
            Icon {
                iconName: "go-next-symbolic"
                implicitSize: 14
                color: Config.styling.text1
            }
        }
        onClicked: root.vpnView = true
    }

    DashboardSection {
        visible: root.vpnView
        Layout.fillWidth: true

        VpnSection {
            id: vpnSection
            Layout.fillWidth: true
            pickerOpen: root.vpnView
            detailed: DashboardPresentation.detailed
            tabSwipeTarget: root.tabSwipeTarget
        }
    }

    AvailableNetworksSection {
        id: availableNetworks
        visible: root.showWifi
        Layout.fillWidth: true
        interactionState: interactionState
        networks: root.disconnectedNetworks
        contentWidth: root.contentWidth
        itemSpacing: root.itemSpacing
        rowHeight: root.rowHeight
        iconSlotWidth: root.iconSlotWidth
        itemIconSize: root.itemIconSize
        itemTextSize: root.itemTextSize
        itemSubtextSize: root.itemSubtextSize
        iconTextGap: root.iconTextGap
        horizontalPadding: root.horizontalPadding
        verticalPadding: root.wifiRowVerticalPadding
        tabSwipeTarget: root.tabSwipeTarget
    }
}
