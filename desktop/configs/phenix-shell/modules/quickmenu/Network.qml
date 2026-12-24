import QtQuick
import QtQuick.Layouts
import QtQuick.Controls.Basic
import Quickshell
import "../../services/domains" as Model

import qs.services
import qs.components
import "network"

DashboardPage {
    id: root
    property bool vpnView: false
    required property Model.NetworkDomain networkState
    required property Model.TrafficState traffic
    readonly property var wifiState: networkState.wifi
    readonly property var vpnState: networkState.vpn
    readonly property bool showNetworkingSwitch: !root.networkState.networkingEnabled || root.detailed
    readonly property bool showWifi: !vpnView && root.networkState.networkingEnabled && root.wifiState.wifiHardwareEnabled

    function closeLocalView() {
        if (!vpnView)
            return false;
        if (!vpnSection.dismissPickerLayer())
            vpnView = false;
        return true;
    }

    readonly property var domain: vpnView ? vpnState : wifiState
    title: domain.pageTitle
    subtitle: domain.pageSubtitle
    accentColor: domain.accent
    fillHeight: showWifi && root.wifiState.wifiEnabled && disconnectedNetworks.length > 0
    scrollable: !fillHeight
    headerAccessory: vpnView ? backButton : showNetworkingSwitch ? networkingToggle : null

    Component {
        id: networkingToggle
        SemanticRow {
            group: SemanticRow.Compact
            SemanticLabel {
                role: SemanticLabel.Supporting
                text: qsTr("Networking")
                Layout.alignment: Qt.AlignVCenter
            }
            DomainToggleSwitch {
                objectName: "networkMasterToggle"
                Accessible.name: qsTr("Networking")
                accentColor: root.accentColor
                observedChecked: root.networkState.networkingEnabled
                onChangeRequested: requested => root.networkState.setNetworkingEnabled(requested)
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
    readonly property int rowHeight: 36
    readonly property int iconSlotWidth: 28
    readonly property int iconSize: 20
    readonly property int itemIconSize: 22
    readonly property int itemTextSize: 16
    readonly property int itemSubtextSize: 12
    readonly property int wifiRowVerticalPadding: 0
    property var shellScreenState: null
    readonly property string pendingWifiNetworkId: shellScreenState?.pendingWifiNetworkId ?? ""

    readonly property bool pendingVpnSettings: shellScreenState?.pendingVpnSettings ?? false

    function consumeVpnSettings() {
        if (!pendingVpnSettings)
            return;
        shellScreenState.pendingVpnSettings = false;
        vpnView = true;
    }

    function consumeWifiTarget() {
        const id = pendingWifiNetworkId;
        if (!id)
            return;
        shellScreenState.pendingWifiNetworkId = "";
        const target = root.wifiState.networks.find(item => item.id === id && !item.connected);
        if (!target)
            return;
        vpnView = false;
        interactionState.lockInteractionFor(target, true);
        interactionState.interactiveShowPasswordInput = root.wifiState.securityNeedsPsk(target.security);
        Qt.callLater(availableNetworks.revealFirstNetwork);
    }

    onPendingWifiNetworkIdChanged: Qt.callLater(consumeWifiTarget)
    onPendingVpnSettingsChanged: Qt.callLater(consumeVpnSettings)
    Component.onCompleted: {
        Qt.callLater(consumeWifiTarget);
        Qt.callLater(consumeVpnSettings);
    }

    NetworkInteractionState {
        id: interactionState
        networks: root.wifiState.networks
        networkKeyFn: root.wifiState.networkKey
    }
    readonly property var displayedNetworks: interactionState.displayedNetworks(root.wifiState.networks)
    readonly property var connectedNetworks: displayedNetworks.filter(network => network.connected)
    readonly property var disconnectedNetworks: displayedNetworks.filter(network => !network.connected)

    onShowWifiChanged: {
        if (!showWifi)
            interactionState.unlockInteraction();
    }

    Connections {
        target: root.wifiState
        function onNetworksChanged() {
            const observed = root.wifiState.networks;
            if (interactionState.expandedNetworkKey && !observed.some(
                    network => interactionState.networkKey(network) === interactionState.expandedNetworkKey))
                interactionState.expandedNetworkKey = "";
            interactionState.validateSelection(observed);
        }
        function onWifiEnabledChanged() {
            if (!root.wifiState.wifiEnabled)
                interactionState.unlockInteraction();
        }
    }

    WifiSection {
        forcedDetailed: root.detailed
        networkState: root.networkState
        traffic: root.traffic
        visible: !root.vpnView && root.networkState.networkingEnabled
            && (root.connectedNetworks.length > 0 || root.networkState.wired.connected)
        Layout.fillWidth: true
        interactionState: interactionState
        connectedNetworks: root.connectedNetworks
        contentWidth: root.contentWidth
        rowHeight: root.rowHeight
        iconSlotWidth: root.iconSlotWidth
        itemIconSize: root.itemIconSize
        itemTextSize: root.itemTextSize
        itemSubtextSize: root.itemSubtextSize
        verticalPadding: root.wifiRowVerticalPadding
    }

    DashboardListRow {
        objectName: "vpnOpenDetails"
        visible: !root.vpnView && root.vpnState.visibleInNetwork
        title: root.vpnState.pageTitle
        subtitle: root.vpnState.networkSubtitle
        status: root.vpnState.networkStatus
        statusColor: root.vpnState.accent
        iconName: root.vpnState.glyph
        iconColor: root.vpnState.accent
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

        inheritedDetailed: root.detailed
        visible: root.vpnView
        Layout.fillWidth: true

        VpnSection {
            id: vpnSection
            vpnState: root.vpnState
            traffic: root.traffic
            Layout.fillWidth: true
            pickerOpen: root.vpnView
            detailed: root.detailed
            tabSwipeTarget: root.tabSwipeTarget
        }
    }

    AvailableNetworksSection {
        inheritedDetailed: root.detailed
        networkState: root.networkState
        traffic: root.traffic
        id: availableNetworks
        visible: root.showWifi
        Layout.fillWidth: true
        interactionState: interactionState
        networks: root.disconnectedNetworks
        contentWidth: root.contentWidth
        rowHeight: root.rowHeight
        iconSlotWidth: root.iconSlotWidth
        itemIconSize: root.itemIconSize
        itemTextSize: root.itemTextSize
        itemSubtextSize: root.itemSubtextSize
        verticalPadding: root.wifiRowVerticalPadding
        tabSwipeTarget: root.tabSwipeTarget
    }
}
