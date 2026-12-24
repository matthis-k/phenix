pragma ComponentBehavior: Bound

import QtQuick
import qs.services

QtObject {
    id: network

    required property QtObject backend
    required property QtObject interfaceBackend

    readonly property WifiDomain wifi: WifiDomain { backend: network.backend }
    required property VpnDomain vpn
    readonly property QtObject wired: QtObject {
        readonly property bool connected: network.backend.hasWiredConnection
        readonly property string deviceName: network.backend.wiredDeviceName
        function disconnect() { return network.backend.disconnectWired(); }
    }
    readonly property QtObject interfaces: QtObject {
        readonly property var active: {
            const _ = network.interfaceBackend.revision;
            return network.interfaceBackend.activeInterface();
        }
        readonly property string lastError: network.interfaceBackend.lastError
        function formatAddresses(addresses) { return network.interfaceBackend.formatAddresses(addresses); }
    }

    readonly property bool connected: network.backend.connected
    readonly property bool networkingEnabled: network.backend.networkingEnabled
    readonly property string connectivity: network.backend.connectivity
    readonly property string iconName: network.backend.iconName
    function connectivityLabel(state) { return network.backend.connectivityLabel(state); }
    function setNetworkingEnabled(value) { return network.backend.setNetworkingEnabled(value); }
    function executePayload(payload) { return network.backend.executePayload(payload); }

    readonly property string indicatorLabel: vpn.connected ? qsTr("Network and VPN") : qsTr("Network")
    readonly property bool showLinkSummary: networkingEnabled && !!(wifi.connectedSsid || wired.connected || vpn.connected)
    readonly property string hoverStatus: {
        let details;
        if (!network.networkingEnabled)
            details = qsTr("Networking disabled");
        else if (wifi.connecting)
            details = wifi.currentOperationTarget
                ? qsTr("Connecting to %1…").arg(wifi.currentOperationTarget) : qsTr("Connecting…");
        else {
            const links = [];
            if (wired.connected) links.push(qsTr("Ethernet connected"));
            if (wifi.connectedSsid) {
                const signal = wifi.connectedNetwork?.strength;
                links.push(Number.isFinite(signal) && signal >= 0 && signal <= 100
                    ? qsTr("Wi-Fi: %1 · %2% signal").arg(wifi.connectedSsid).arg(Math.round(signal))
                    : qsTr("Wi-Fi: %1").arg(wifi.connectedSsid));
            }
            if (links.length > 0) {
                details = links.join("\n");
                if (network.connectivity === "portal") details += "\n" + qsTr("Sign-in required");
                else if (network.connectivity === "limited") details += "\n" + qsTr("Limited connectivity");
                else if (network.connectivity === "none") details += "\n" + qsTr("No internet");
            } else if (!wifi.wifiHardwareEnabled) details = qsTr("Wi-Fi unavailable");
            else if (!wifi.checked) details = qsTr("Wi-Fi disabled");
            else if (wifi.scanning) details = qsTr("Scanning for Wi-Fi…");
            else details = qsTr("Wi-Fi not connected");
        }

        if (vpn.available || vpn.connecting || vpn.connected)
            details += "\n" + qsTr("VPN: %1").arg((vpn.connected && vpn.location) || vpn.statusText);
        return details;
    }
}
