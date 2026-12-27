pragma ComponentBehavior: Bound

import QtQuick
import qs.services
import "../../services/domains" as Model

Model.ToggleDomain {
    id: wifi

    required property QtObject backend
    property string connectivity: backend.connectivity
    role: "wifi"
    label: qsTr("Wi-Fi")
    pageTitle: qsTr("Network")
    glyph: wifi.backend.wifiStatusIconName
    checked: wifi.backend.wifiEnabled
    switchAvailable: wifi.backend.networkingEnabled && wifi.backend.wifiHardwareEnabled
    marquee: true
    onToggleRequested: checked => wifi.backend.setWifiEnabled(checked)

    status: {
        if (!wifi.backend.networkingEnabled) return qsTr("Networking off");
        if (!wifi.backend.wifiHardwareEnabled) return qsTr("Unavailable");
        if (!wifi.backend.wifiEnabled) return qsTr("Off");
        if (wifi.backend.connecting) return qsTr("Connecting…");
        if (wifi.backend.scanning) return qsTr("Scanning…");
        if (wifi.backend.currentOperationLastError) {
            if (wifi.backend.currentOperationKind === "scan") return qsTr("Scan failed");
            return qsTr("Connection failed");
        }
        return wifi.backend.connectedSsid || qsTr("Not connected");
    }
    pageSubtitle: {
        if (!wifi.backend.networkingEnabled) return qsTr("Networking is off");
        if (wifi.backend.connecting) {
            const target = wifi.backend.currentOperationTarget;
            if (target) return qsTr("Connecting to %1…").arg(target);
            return qsTr("Connecting…");
        }
        if (wifi.backend.currentOperationLastError) return qsTr("Last network action failed");
        if (!wifi.backend.connected) return qsTr("No active connection");
        switch (wifi.connectivity) {
        case "portal": return qsTr("Sign-in required");
        case "limited": return qsTr("Limited connectivity");
        default: return ""; // Current connection identifies the interface already.
        }
    }
    accent: {
        if (!wifi.backend.networkingEnabled) return Config.styling.text1;
        if (wifi.backend.connecting || ["portal", "limited"].includes(wifi.connectivity))
            return Config.styling.warning;
        if (wifi.backend.connected) return Config.styling.good;
        if (wifi.backend.wifiEnabled) return Config.styling.warning;
        return Config.styling.text1;
    }
    readonly property bool wifiEnabled: checked
    readonly property bool wifiAvailable: wifi.backend.wifiAvailable
    readonly property bool wifiHardwareEnabled: wifi.backend.wifiHardwareEnabled
    readonly property bool connecting: wifi.backend.connecting
    readonly property bool scanning: wifi.backend.scanning
    readonly property bool busy: wifi.backend.busy
    readonly property string connectedSsid: wifi.backend.connectedSsid
    readonly property var connectedNetwork: wifi.backend.connectedNetwork
    readonly property string wifiStatusIconName: wifi.backend.wifiStatusIconName
    readonly property var networks: wifi.backend.networks
    readonly property string currentOperationTarget: wifi.backend.currentOperationTarget
    readonly property string currentOperationKind: wifi.backend.currentOperationKind
    readonly property string currentOperationLastError: wifi.backend.currentOperationLastError
    function wifiIconName(network) { return wifi.backend.wifiIconName(network); }
    function networkKey(network) { return wifi.backend.networkKey(network); }
    function securityNeedsPsk(security) { return wifi.backend.securityNeedsPsk(security); }
    function isOpenNetwork(network) { return wifi.backend.isOpenNetwork(network); }
    function securityLabel(network) { return wifi.backend.securityLabel(network); }
    function wifiChannel(frequency) { return wifi.backend.wifiChannel(frequency); }
    function wifiBand(frequency) { return wifi.backend.wifiBand(frequency); }
    function connectNetwork(id, options) { return wifi.backend.connectNetwork(id, options); }
    function connectToNetwork(ssid, password) { return wifi.backend.connectToNetwork(ssid, password); }
    function disconnectWifi() { return wifi.backend.disconnectWifi(); }
    function rescan(callback) { return wifi.backend.rescan(callback); }

    function scanRows(items) {
        const rows = new Map();
        for (const network of items) {
            const key = networkKey(network);
            if (!key || rows.has(key))
                continue;
            // nmcli refresh can mutate the source objects in place. Keep an
            // independent view snapshot so a retained row still sees new facts.
            rows.set(key, { key, network: Object.assign({}, network) });
        }
        return Array.from(rows.values());
    }

    function connectSelectedNetwork(selected, password) {
        if (!selected || !wifi.wifiAvailable || !wifi.switchAvailable || wifi.connecting)
            return false;
        const key = networkKey(selected);
        const current = networks.find(network => networkKey(network) === key);
        if (!current || current.connected || current.security !== selected.security)
            return false;
        return connectToNetwork(current.ssid, password);
    }

    function needsPassword(network) {
        return !!network && securityNeedsPsk(network.security) && !isOpenNetwork(network);
    }

    function describeNetwork(network) {
        if (!network) return { title: qsTr("Unavailable"),
            subtitle: qsTr("Network unavailable"), status: qsTr("Available") };
        const strength = network.strength || Math.round((network.signalStrength || 0) * 100);
        const security = isOpenNetwork(network) ? qsTr("Open") : network.security;
        let status = qsTr("Available");
        if (network.connected) status = qsTr("Connected");
        else if (needsPassword(network)) status = qsTr("Secured");
        return { title: network.ssid || qsTr("Hidden network"),
            subtitle: `${security} | ${strength}%`, status };
    }
}
