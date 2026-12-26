import QtQml
import Quickshell
import "SystemActionCommands.js" as SystemCommands

// Explicit command port for non-control system capabilities used by launcher
// action payloads. The launcher executor only understands the port contract.
QtObject {
    id: root

    required property var brightness
    required property var audio
    required property var power
    required property var network
    // Services that plugins add: DesktopActionsBackend.extensions.
    property var extensions: []
    required property var bluetooth
    required property var notifications
    required property var session
    property var dashboard: null
    property var runScreenshot: null

    function execute(payload) {
        if (!payload || !payload.service)
            return false;

        switch (String(payload.service)) {
        case "screenshot": {
            const command = SystemCommands.screenshotCommand(payload.op);
            if (!command) return false;
            if (root.runScreenshot) return root.runScreenshot(command) !== false;
            Quickshell.execDetached({ command: command });
            return true;
        }
        case "brightness":
            if (brightness?.available === false) return false;
            return brightness.executePayload ? brightness.executePayload(payload) : false;
        case "audio":
            return audio.executePayload(payload);
        case "power":
            return power.executePayload(payload);
        case "network":
            return network.executePayload(payload);
        case "bluetooth":
            return bluetooth.executePayload(payload);
        case "notifications":
            return notifications.executePayload ? notifications.executePayload(payload) : false;
        case "session":
            return session.executePayload(payload);
        case "dashboard":
            if (!dashboard?.openDashboard)
                return false;
            if (payload.link && dashboard.openNetworkLink)
                dashboard.openNetworkLink(payload.link);
            else if (payload.tab === "wifi" && dashboard.openWifiNetwork)
                dashboard.openWifiNetwork("");
            else
                dashboard.openDashboard(payload.tab || "overview");
            return true;
        default: {
            const extension = extensions.find(entry => entry.service === payload.service);
            return extension ? extension.execute(payload) : false;
        }
        }
    }
}
