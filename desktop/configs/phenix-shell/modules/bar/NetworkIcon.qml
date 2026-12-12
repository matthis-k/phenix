import qs.services

StatusIcon {
    id: root

    readonly property var connectedNetwork: NetworkService.connectedNetwork

    label: VpnService.connected ? qsTr("Network and VPN") : qsTr("Network")
    iconName: {
        if (NetworkService.hasWiredConnection)
            return "network-wired-symbolic";

        if (!NetworkService.wifiHardwareEnabled)
            return "network-wireless-disabled-symbolic";

        if (connectedNetwork)
            return NetworkService.wifiIconName(connectedNetwork);

        return NetworkService.wifiEnabled ? "network-wireless-offline-symbolic" : "network-wireless-disabled-symbolic";
    }
    hoverStatus: {
        const network = NetworkService;
        let details;
        if (!network.networkingEnabled)
            details = qsTr("Networking disabled");
        else if (network.connecting)
            details = network.currentOperationTarget
                ? qsTr("Connecting to %1…").arg(network.currentOperationTarget) : qsTr("Connecting…");
        else {
            const links = [];
            if (network.hasWiredConnection) links.push(qsTr("Ethernet connected"));
            if (network.connectedSsid) links.push(qsTr("Wi-Fi: %1").arg(network.connectedSsid));
            if (links.length > 0) {
                details = links.join("\n");
                if (network.connectivity === "portal") details += "\n" + qsTr("Sign-in required");
                else if (network.connectivity === "limited") details += "\n" + qsTr("Limited connectivity");
                else if (network.connectivity === "none") details += "\n" + qsTr("No internet");
            } else if (!network.wifiHardwareEnabled) details = qsTr("Wi-Fi unavailable");
            else if (!network.wifiEnabled) details = qsTr("Wi-Fi disabled");
            else if (network.scanning) details = qsTr("Scanning for Wi-Fi…");
            else details = qsTr("Wi-Fi not connected");
        }

        if (VpnService.connecting)
            details += "\n" + qsTr("VPN connecting…");
        else if (VpnService.connected)
            details += "\n" + (VpnService.location ? qsTr("VPN: %1").arg(VpnService.location) : qsTr("VPN connected"));
        else if (VpnService.available)
            details += "\n" + qsTr("VPN disconnected");
        return details;
    }
    tabName: "wifi"
    overlayIconName: VpnService.available ? "network-vpn-symbolic" : ""
    overlayIconColor: VpnService.connected ? Config.styling.good : Config.styling.critical
}
