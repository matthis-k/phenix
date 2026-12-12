pragma Singleton

import QtQml
import Quickshell

Singleton {
    id: root

    readonly property string overviewMode: "overview"
    readonly property string detailedMode: "detailed"
    readonly property var tabOrder: [
        "wifi",
        "bluetooth",
        "audio",
        "notifications",
        "energy",
        "stats",
        "overview"
    ]

    property string mode: overviewMode
    readonly property bool detailed: mode === detailedMode

    // Shared by the status strip, Overview controls, and expanded tab headers.
    function accentFor(role) {
        switch (role) {
        case "wifi":
            if (!NetworkService.networkingEnabled)
                return Config.styling.text1;
            if (NetworkService.connecting || NetworkService.connectivity === "portal"
                    || NetworkService.connectivity === "limited")
                return Config.styling.warning;
            if (NetworkService.hasWiredConnection || NetworkService.connected)
                return Config.styling.good;
            return NetworkService.wifiEnabled ? Config.styling.warning : Config.styling.text1;
        case "vpn": return VpnService.iconColor;
        case "bluetooth": return BluetoothService.iconColor;
        case "audio": return AudioService.outputIconColor;
        case "notifications":
            return NotificationCenter.hasCritical ? Config.styling.critical
                : NotificationCenter.doNotDisturbEnabled ? Config.styling.warning : Config.styling.text0;
        case "energy":
            return PowerService.hasBattery ? PowerService.iconColor : Config.styling.text1;
        case "brightness":
            return Brightness.percent > 0 ? Config.colors.yellow : Config.styling.text1;
        case "stats":
            if (Stats.cpuPercent >= 90 || Stats.memoryPercent >= 90)
                return Config.styling.critical;
            return Stats.cpuPercent >= 70 || Stats.memoryPercent >= 75
                ? Config.styling.warning : Config.styling.text0;
        case "overview":
            if (NotificationCenter.hasCritical || (PowerService.hasBattery && PowerService.batteryPercent <= 10))
                return Config.styling.critical;
            if (AudioService.outputMuted || (!NetworkService.connectedSsid && !NetworkService.hasWiredConnection))
                return Config.styling.warning;
            return Config.styling.primaryAccent;
        default: return Config.styling.text0;
        }
    }

    function normalizeMode(value) {
        return String(value || "").toLowerCase() === root.detailedMode
            ? root.detailedMode
            : root.overviewMode;
    }

    function setMode(value) {
        root.mode = root.normalizeMode(value);
    }

    function toggle() {
        root.mode = root.detailed ? root.overviewMode : root.detailedMode;
    }
}
