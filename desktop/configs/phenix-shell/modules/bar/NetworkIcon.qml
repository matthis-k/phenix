import QtQuick
import qs.services

StatusIcon {
    id: root

    readonly property var connectedNetwork: NetworkService.connectedNetwork

    statusGlyph: {
        if (iconName === "network-wired-symbolic") return "ethernet";
        if (iconName === "network-wireless-disabled-symbolic") return "wifi-off";
        const match = /^network-wireless-signal-(weak|ok|good|excellent)-symbolic$/.exec(iconName);
        return "wifi-" + (match ? match[1] : "offline");
    }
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
            if (network.connectedSsid) {
                const signal = connectedNetwork?.strength;
                links.push(Number.isFinite(signal) && signal >= 0 && signal <= 100
                    ? qsTr("Wi-Fi: %1 · %2% signal").arg(network.connectedSsid).arg(Math.round(signal))
                    : qsTr("Wi-Fi: %1").arg(network.connectedSsid));
            }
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

        if (VpnService.available || VpnService.connecting || VpnService.connected)
            details += "\n" + qsTr("VPN: %1").arg((VpnService.connected && VpnService.location) || VpnService.statusText);
        return details;
    }
    toolTipContent: NetworkService.networkingEnabled
        && (NetworkService.connectedSsid || NetworkService.hasWiredConnection || VpnService.connected) ? connectionSummary : null
    Component {
        id: connectionSummary
        TooltipNetworkStatus {
            network: NetworkService
            vpn: VpnService
        }
    }

    tabName: "wifi"
    overlayIconName: VpnService.available ? "network-vpn-symbolic" : ""
    overlayIconColor: DashboardPresentation.accentFor("vpn")
}
