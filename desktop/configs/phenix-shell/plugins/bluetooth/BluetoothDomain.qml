pragma ComponentBehavior: Bound

import QtQuick
import qs.services
import "../../services/domains" as Model

Model.ToggleDomain {
    id: bluetooth

    required property QtObject backend
    role: "bluetooth"
    label: qsTr("Bluetooth")
    glyph: bluetooth.backend.iconName
    accent: bluetooth.backend.iconColor
    checked: bluetooth.backend.enabled
    switchAvailable: bluetooth.backend.available && !bluetooth.backend.blocked
    readonly property bool canDiscover: switchAvailable && checked
    onToggleRequested: checked => bluetooth.backend.setEnabled(checked)

    status: {
        if (!bluetooth.backend.available) return qsTr("Unavailable");
        if (bluetooth.backend.blocked) return qsTr("Blocked");
        if (!checked) return qsTr("Off");
        if (!bluetooth.backend.connectedCount) return qsTr("On");
        return qsTr("%1 connected").arg(bluetooth.backend.connectedCount);
    }
    pageSubtitle: {
        if (!bluetooth.backend.available) return qsTr("Bluetooth unavailable");
        if (bluetooth.backend.blocked) return qsTr("Bluetooth is blocked");
        if (!checked) return qsTr("Bluetooth is off");
        if (bluetooth.backend.scanning) return qsTr("Scanning…");
        if (!bluetooth.backend.connectedCount) return qsTr("No devices connected");
        return "";
    }
    readonly property bool available: bluetooth.backend.available
    readonly property bool blocked: bluetooth.backend.blocked
    readonly property bool scanning: bluetooth.backend.scanning
    readonly property var devices: bluetooth.backend.devices
    readonly property var connectedDevices: bluetooth.backend.connectedDevices
    readonly property string state: bluetooth.backend.state
    readonly property int revision: bluetooth.backend._revision
    function launcherOperation(device) { return bluetooth.backend.launcherOperation(device); }
    function deviceKey(device) { return bluetooth.backend.deviceKey(device); }
    function displayName(device) { return bluetooth.backend.displayName(device); }
    function batteryLabel(device) { return bluetooth.backend.batteryLabel(device); }
    function deviceTypeLabel(device) { return bluetooth.backend.deviceTypeLabel(device); }
    function deviceStatusLabel(device) { return bluetooth.backend.deviceStatusLabel(device); }
    function connectDevice(deviceOrId) { return bluetooth.backend.connectDevice(deviceOrId); }
    function disconnectDevice(deviceOrId) { return bluetooth.backend.disconnectDevice(deviceOrId); }
    function pairOrCancelDevice(device) { return bluetooth.backend.pairOrCancelDevice(device); }
    function isCurrentDevice(device) {
        return canDiscover && !!device && devices.includes(device);
    }
    function forgetDevice(device) {
        if (isCurrentDevice(device) && (device.paired || device.bonded))
            return bluetooth.backend.forgetDevice(device);
        return false;
    }
    function toggleTrusted(device) {
        if (isCurrentDevice(device) && (device.paired || device.bonded || device.trusted))
            return bluetooth.backend.toggleTrusted(device);
        return false;
    }
    function scan(value) { return bluetooth.backend.scan(value); }
    function executePayload(payload) { return bluetooth.backend.executePayload(payload); }

    readonly property string emptyText: {
        if (!available) return qsTr("Connect a Bluetooth adapter to scan.");
        if (blocked) return qsTr("Unblock Bluetooth to scan.");
        if (!checked) return qsTr("Turn on Bluetooth to scan.");
        return scanning ? "" : qsTr("No Bluetooth devices found");
    }

    function discoverIfEmpty() {
        if (canDiscover && !scanning && devices.length === 0)
            scan(true);
    }

    readonly property string hoverStatus: {
        switch (bluetooth.state) {
        case "unavailable": return qsTr("No Bluetooth adapter");
        case "blocked": return qsTr("Bluetooth blocked");
        case "disabled": return qsTr("Bluetooth disabled");
        case "connected": {
            const devices = bluetooth.connectedDevices;
            const names = devices.slice(0, 2).map(device => bluetooth.displayName(device));
            if (devices.length > names.length)
                names.push(qsTr("+%n more", "", devices.length - names.length));
            return names.length ? qsTr("Connected: %1").arg(names.join(", ")) : qsTr("Connected");
        }
        default: return bluetooth.scanning ? qsTr("Scanning for devices…") : qsTr("On · No devices connected");
        }
    }

    function describeDevice(device) {
        if (!device) return {
            title: qsTr("Unavailable"), subtitle: qsTr("Device unavailable"),
            detailTitle: qsTr("Bluetooth device"), status: qsTr("Unavailable"),
            action: qsTr("Connect"), actionKey: "", canActivate: false, waiting: false, detail: ""
        };
        const reported = deviceStatusLabel(device);
        const changingLink = reported === "Connecting" || reported === "Disconnecting";
        let status = qsTr("Available");
        if (reported === "Connecting") status = qsTr("Connecting…");
        else if (reported === "Disconnecting") status = qsTr("Disconnecting…");
        else if (device.pairing) status = qsTr("Pairing…");
        else if (device.connected) status = qsTr("Connected");
        else if (device.paired) status = qsTr("Paired");

        const operation = operationForDevice(device);
        const actionKey = changingLink ? "" : operation;
        let action = qsTr("Connect");
        switch (operation) {
        case "disconnect": action = qsTr("Disconnect"); break;
        case "pair": action = qsTr("Pair"); break;
        case "cancelPair": action = qsTr("Cancel"); break;
        }

        const title = displayName(device);
        const battery = device.batteryAvailable ? batteryLabel(device) : "";
        const flags = [
            device.connected && device.paired ? qsTr("Paired") : "",
            device.bonded ? qsTr("Bonded") : "",
            device.trusted ? qsTr("Trusted") : "",
            device.wakeAllowed ? qsTr("Wake allowed") : "",
            device.blocked ? qsTr("Blocked") : ""
        ].filter(Boolean);
        return {
            title, detailTitle: title, status, action, actionKey,
            canActivate: actionKey !== "",
            waiting: changingLink || !!device.pairing,
            subtitle: device.connected ? battery : "",
            fullSubtitle: [deviceTypeLabel(device), battery].filter(Boolean).join(" · "),
            detail: [
                device.address ? qsTr("Address: %1").arg(device.address) : "",
                device.adapter ? qsTr("Adapter: %1").arg(device.adapter.name || device.adapter.adapterId) : "",
                flags.join(" · ")
            ].filter(Boolean).join("\n")
        };
    }

    function operationForDevice(device) {
        if (device.connected) return "disconnect";
        if (!device.paired) return device.pairing ? "cancelPair" : "pair";
        return "connect";
    }

    function activateDevice(device) {
        if (!isCurrentDevice(device)) return false;
        switch (describeDevice(device).actionKey) {
        case "disconnect": return disconnectDevice(device);
        case "pair":
        case "cancelPair": return pairOrCancelDevice(device);
        case "connect": return connectDevice(device);
        default: return false;
        }
    }
}
