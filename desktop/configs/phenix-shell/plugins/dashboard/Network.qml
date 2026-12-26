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
    // The link whose page is open instead of the network list.
    property var openLink: null
    required property Model.NetworkDomain networkState
    required property Model.TrafficState traffic
    readonly property var wifiState: networkState.wifi
    readonly property bool showNetworkingSwitch: !root.networkState.networkingEnabled || root.detailed
    readonly property bool showWifi: !openLink && root.networkState.networkingEnabled && root.wifiState.wifiHardwareEnabled

    function closeLocalView() {
        if (!openLink)
            return false;
        if (!linkView.item?.closeLocalView?.())
            openLink = null;
        return true;
    }

    readonly property var domain: openLink ?? wifiState
    title: domain.pageTitle
    subtitle: domain.pageSubtitle
    accentColor: domain.accent
    fillHeight: showWifi && root.wifiState.wifiEnabled && disconnectedNetworks.length > 0
    scrollable: !fillHeight
    headerAccessory: openLink ? backButton : showNetworkingSwitch ? networkingToggle : null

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
            objectName: "networkLinkBack"
            text: qsTr("Back")
            accessibleName: qsTr("Back to Networking")
            onClicked: root.openLink = null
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

    readonly property string pendingNetworkLink: shellScreenState?.pendingNetworkLink ?? ""

    function consumeNetworkLink() {
        const role = pendingNetworkLink;
        if (!role)
            return;
        shellScreenState.pendingNetworkLink = "";
        openLink = networkState.links.find(link => link.role === role) ?? null;
    }

    function consumeWifiTarget() {
        const id = pendingWifiNetworkId;
        if (!id)
            return;
        shellScreenState.pendingWifiNetworkId = "";
        const target = root.wifiState.networks.find(item => item.id === id && !item.connected);
        if (!target)
            return;
        openLink = null;
        interactionState.lockInteractionFor(target, true);
        interactionState.interactiveShowPasswordInput = root.wifiState.securityNeedsPsk(target.security);
        Qt.callLater(availableNetworks.revealFirstNetwork);
    }

    onPendingWifiNetworkIdChanged: Qt.callLater(consumeWifiTarget)
    onPendingNetworkLinkChanged: Qt.callLater(consumeNetworkLink)
    Component.onCompleted: {
        Qt.callLater(consumeWifiTarget);
        Qt.callLater(consumeNetworkLink);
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
        visible: !root.openLink && root.networkState.networkingEnabled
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

    Repeater {
        model: root.networkState.links
        DashboardListRow {
            required property var modelData
            objectName: "networkLink:" + modelData.role
            visible: !root.openLink && modelData.shown
            title: modelData.pageTitle
            subtitle: modelData.networkSubtitle
            status: modelData.networkStatus
            statusColor: modelData.accent
            iconName: modelData.glyph
            iconColor: modelData.accent
            titleSize: 13
            subtitleSize: 12
            minimumRowHeight: 44
            backgroundColor: Config.styling.bg1
            accessibleName: qsTr("Open %1 settings").arg(modelData.label)
            accessibleDescription: [status, subtitle].filter(Boolean).join(" · ")
            accessory: Component {
                Icon {
                    iconName: "go-next-symbolic"
                    implicitSize: 14
                    color: Config.styling.text1
                }
            }
            onClicked: root.openLink = modelData
        }
    }

    DashboardSection {
        inheritedDetailed: root.detailed
        visible: !!root.openLink
        Layout.fillWidth: true

        Loader {
            id: linkView
            Layout.fillWidth: true
            sourceComponent: root.openLink?.detailView ?? null
            onLoaded: item.page = root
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
