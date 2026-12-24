pragma ComponentBehavior: Bound

import QtQuick
import qs.services

ToggleDomain {
    id: vpn

    required property QtObject backend
    role: "vpn"
    page: "wifi"
    label: qsTr("VPN")
    pageTitle: vpn.backend.providerName
    glyph: vpn.backend.iconName
    accent: vpn.backend.iconColor
    marquee: true
    checked: vpn.backend.requested
    switchAvailable: vpn.backend.available && (vpn.backend.managed || !vpn.backend.connecting)
    onToggleRequested: checked => {
        if (checked) vpn.backend.connect(null);
        else vpn.backend.disconnect();
    }
    status: {
        if (vpn.backend.currentOperationLastError !== "") {
            if (!vpn.backend.connected) return qsTr("Connection failed");
            return qsTr("Switch failed · %1").arg(vpn.backend.location || qsTr("Still connected"));
        }
        if (vpn.backend.connecting) return vpn.backend.statusText;
        if (vpn.backend.connected && vpn.backend.location) return vpn.backend.location;
        return vpn.backend.statusText;
    }
    readonly property bool available: vpn.backend.available
    readonly property bool busy: vpn.backend.busy
    readonly property string city: vpn.backend.city
    readonly property bool connected: vpn.backend.connected
    readonly property bool connecting: vpn.backend.connecting
    readonly property string country: vpn.backend.country
    readonly property string currentOperationKind: vpn.backend.currentOperationKind
    readonly property string currentOperationLastError: vpn.backend.currentOperationLastError
    readonly property string currentOperationTarget: vpn.backend.currentOperationTarget
    readonly property var destinations: vpn.backend.destinations
    readonly property color iconColor: vpn.backend.iconColor
    readonly property string iconName: vpn.backend.iconName
    readonly property string location: vpn.backend.location
    readonly property bool managed: vpn.backend.managed
    readonly property bool needsSignIn: vpn.backend.needsSignIn
    readonly property bool onDedicatedIp: vpn.backend.onDedicatedIp
    readonly property string protocol: vpn.backend.protocol
    readonly property string providerName: vpn.backend.providerName
    readonly property bool requested: vpn.backend.requested
    readonly property string server: vpn.backend.server
    readonly property string statusDetail: vpn.backend.statusDetail
    readonly property string statusText: vpn.backend.statusText
    readonly property string technology: vpn.backend.technology
    function connect(destinationId, city) { return vpn.backend.connect(destinationId, city); }
    function toggle() { return vpn.backend.toggle(); }
    function signIn() { return vpn.backend.signIn(); }
    function executePayload(payload) { return vpn.backend.executePayload(payload); }

    readonly property bool visibleInNetwork: available || connected || connecting
    readonly property string networkSubtitle: {
        if (connecting) {
            if (currentOperationTarget && currentOperationTarget !== "fastest")
                return qsTr("Connecting to %1…").arg(currentOperationTarget.replace(/_/g, " "));
            return qsTr("Connecting…");
        }
        if (connected) return [city, country].filter(Boolean).join(", ") || qsTr("Connected");
        if (currentOperationLastError !== "") return qsTr("Connection failed");
        return qsTr("Not connected");
    }
    readonly property string networkStatus: connected && !connecting && networkSubtitle !== qsTr("Connected")
        ? qsTr("Connected") : ""
    readonly property var activeDestination: destinations.find(destination =>
        destination.kind === "country" && locationKey(destination.name) === locationKey(country))
    readonly property var groups: destinations.filter(destination => destination.kind === "group")
    readonly property bool failedConnect: !busy && currentOperationKind === "connect" && currentOperationLastError !== ""
    readonly property string operationLocation: currentOperationTarget === "fastest"
        ? qsTr("Fastest server") : currentOperationTarget.replace(/_/g, " ")

    function locationKey(value) {
        return String(value || "").replace(/_/g, " ").trim().toLowerCase();
    }
    required property Component cityLookupComponent
}
