pragma Singleton
pragma ComponentBehavior: Bound

import QtQuick
import Quickshell
import qs.services

Singleton {
    id: root

    readonly property var tracer: Logger.scope("vpn.service", { category: "vpn" })
    readonly property var prof: Profiler.scope("vpn.service", { category: "vpn" })

    readonly property var backend: NordVPN

    readonly property bool available: NordVPN.available || NordVPN.managed
    readonly property bool connected: NordVPN.managed && NordVPN.managedPhase
        ? state === "connected" : NordVPN.connected
    readonly property bool connecting: state === "connecting"
    readonly property bool managed: NordVPN.managed
    readonly property bool requested: NordVPN.managed ? NordVPN.effectiveRequested : NordVPN.connected || NordVPN.connecting
    readonly property bool waiting: state === "waiting"
    readonly property bool needsSignIn: state === "sign-in"
    readonly property string target: NordVPN.outstandingIntent?.[1]
        ? destinationTitle(NordVPN.outstandingIntent[1]) : NordVPN.resolvedTarget
    readonly property bool busy: NordVPN.busy
    readonly property bool onDedicatedIp: NordVPN.onDedicatedIp
    readonly property string currentOperationKind: NordVPN.currentOperationKind
    readonly property string currentOperationTarget: NordVPN.currentOperationTarget
    readonly property bool currentOperationRunning: NordVPN.currentOperationRunning
    readonly property string currentOperationLastError: NordVPN.currentOperationLastError
    readonly property var operation: NordVPN.operation

    readonly property string providerName: "NordVPN"

    readonly property string state: {
        if (NordVPN.managed) {
            if (NordVPN.outstandingIntent || NordVPN.managedPhase === "working")
                return requested ? "checking" : "disconnecting";
            return NordVPN.managedPhase || (requested ? "checking" : "off");
        }
        if (NordVPN.connecting) return "connecting";
        if (NordVPN.connected) return "connected";
        return available ? "off" : "unavailable";
    }

    function destinationTitle(value) {
        switch (value) {
        case "Dedicated_IP":
        case "dedicated": return qsTr("Dedicated IP");
        case "default": return qsTr("Default");
        case "fastest": return qsTr("Fastest");
        default: return value;
        }
    }

    readonly property string location: NordVPN.country ? `${NordVPN.city}, ${NordVPN.country}` : ""
    readonly property string country: NordVPN.country
    readonly property string city: NordVPN.city
    readonly property string server: NordVPN.server
    readonly property string hostname: NordVPN.hostname
    readonly property string ip: NordVPN.ip
    readonly property string technology: NordVPN.technology
    readonly property string protocol: NordVPN.protocol

    readonly property var destinations: normalizeDestinations()

    function normalizeDestinations() {
        const result = [
            { id: "default", name: qsTr("Default"), value: "default", kind: "preset",
              label: qsTr("Default"), subtext: qsTr("Nix-configured destination") },
            { id: "group-Dedicated_IP", name: qsTr("Dedicated IP"), value: "Dedicated_IP", kind: "group",
              label: qsTr("Dedicated IP"), subtext: qsTr("Use your assigned IP") }
        ];
        const nordDests = NordVPN.destinations || [];
        for (const d of nordDests) {
            if (["dedicated_ip", "dedicated ip"].includes(String(d.value || d.name).toLowerCase()))
                continue;
            result.push({
                id: d.kind === "fastest" ? "fastest" : `${d.kind}-${d.value}`,
                name: d.name,
                value: d.value,
                kind: d.kind,
                label: destinationLabel(d),
                subtext: destinationSubtext(d)
            });
        }
        return result;
    }

    readonly property string iconName: connected ? "network-vpn-symbolic" : "network-vpn-disconnected-symbolic"
    readonly property color iconColor: connected ? Config.styling.good : (connecting ? Config.styling.warning : Config.styling.text1)

    readonly property string label: providerName
    readonly property string statusText: {
        switch (state) {
        case "checking": return qsTr("Checking connection");
        case "starting": return qsTr("Waiting for NordVPN");
        case "waiting":
            if (NordVPN.managedIssue === "portal") return qsTr("Sign in to the network");
            if (NordVPN.managedIssue === "limited") return qsTr("Network has limited internet access");
            if (NordVPN.managedIssue === "networkmanager") return qsTr("Waiting for NetworkManager");
            return qsTr("Waiting for internet");
        case "connecting": return qsTr("Connecting…");
        case "connected": return qsTr("Connected");
        case "disconnecting":
            return NordVPN.managedIssue === "disconnect" ? qsTr("Disconnect did not complete") : qsTr("Disconnecting…");
        case "retrying": {
            const issue = NordVPN.managedIssue;
            if (!NordVPN.retrySeconds) return qsTr("Retrying…");
            if (issue === "timeout") return qsTr("Connection timed out · retry in %1 s").arg(NordVPN.retrySeconds);
            if (issue === "destination") return qsTr("Destination unavailable · retry in %1 s").arg(NordVPN.retrySeconds);
            if (issue === "subscription") return qsTr("Check your subscription · retry in %1 s").arg(NordVPN.retrySeconds);
            return qsTr("Couldn’t connect · retry in %1 s").arg(NordVPN.retrySeconds);
        }
        case "sign-in": return qsTr("Sign in required");
        case "unavailable": return qsTr("NordVPN not responding");
        default: return qsTr("Disconnected");
        }
    }

    readonly property string statusDetail: {
        if (currentOperationLastError) return currentOperationLastError;
        if (connected && location) return location;
        return requested ? target : "";
    }

    function signIn() {
        if (needsSignIn)
            NordVPN.signIn();
    }

    readonly property var presentation: {
        return {
            icon: root.iconName,
            color: root.iconColor,
            label: root.label,
            status: root.statusText,
            state: root.state,
            available: root.available,
            connected: root.connected,
            connecting: root.connecting,
            location: root.location,
            server: root.server,
            country: root.country
        };
    }

    function refresh() {
        root.tracer.trace("refresh");
        NordVPN.refreshStatus();
    }

    function connect(destinationId, city) {
        if (!available)
            return false;
        if (root.busy && !NordVPN.managed) {
            root.tracer.warn("connect.alreadyRunning");
            return false;
        }

        let destination = destinationId === "fastest" || destinationId === "default" ? destinationId : null;
        if (destinationId && !destination) {
            const found = root.destinations.find(d => d.id === destinationId || d.value === destinationId
                || d.name === destinationId);
            if (!found) {
                root.tracer.warn("connect.unknownDestination");
                return false;
            }
            if (city && (found.kind !== "country" || typeof city !== "string"
                    || !city.trim() || city.length > 100 || /^\s*-|[\x00-\x1f\x7f]/.test(city)))
                return false;
            destination = found.value.replace(/ /g, "_");
        } else if (city) {
            return false;
        }
        root.tracer.info("connect", function() { return { destination: destination || "fastest", destinationId: destinationId } });
        NordVPN.connect(destination, city ? city.replace(/ /g, "_") : "");
        return true;
    }

    function disconnect() {
        root.tracer.info("disconnect");
        NordVPN.disconnect();
    }

    function toggle() {
        root.tracer.info("toggle");
        if (root.requested)
            root.disconnect();
        else
            root.connect(null);
    }

    function executePayload(payload) {
        if (!payload || payload.service !== "vpn") {
            if (payload) root.tracer.warn("executePayload.wrongService", function() { return { service: payload.service } });
            return false;
        }

        root.tracer.debug("executePayload", function() { return { op: payload.op } });
        switch (payload.op) {
        case "connect":
            return root.connect(payload.destination || null);
        case "disconnect":
            root.disconnect();
            return true;
        case "toggle":
            root.toggle();
            return true;
        default:
            root.tracer.warn("executePayload.unknownOp", function() { return { op: payload.op } });
            return false;
        }
    }

    function destinationLabel(destination) {
        if (!destination)
            return "Unknown";
        if (destination.kind === "fastest")
            return "Fastest server";
        return destination.name.replace(/_/g, " ");
    }

    function destinationSubtext(destination) {
        if (!destination)
            return "";
        if (destination.kind === "fastest")
            return "Automatic";
        if (destination.kind === "country")
            return "Country";
        return "Group";
    }
}
