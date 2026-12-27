pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io
import qs.services

Singleton {
    id: root

    readonly property var tracer: Logger.scope("nordvpn", { category: "vpn" })
    readonly property var prof: Profiler.scope("nordvpn", { category: "vpn" })

    property bool available: false
    property bool connected: false
    property string status: "Disconnected"
    property string server: ""
    property string hostname: ""
    property string ip: ""
    property string country: ""
    property string city: ""
    property string technology: ""
    property string protocol: ""
    property string postQuantumVpn: ""
    property string transfer: ""
    property string uptime: ""

    property var settings: ({})
    property var countries: []
    property var groups: []
    property string currentOperationKind: ""
    property string currentOperationTarget: ""
    property bool currentOperationRunning: false
    property string currentOperationLastError: ""
    // CLI status has no group field. Track a Dedicated IP session started here by its hostname.
    property string dedicatedHostname: ""
    property bool awaitingConnectStatus: false
    readonly property bool onDedicatedIp: connected && hostname !== "" && hostname === dedicatedHostname

    readonly property var operation: ({
        kind: currentOperationKind,
        target: currentOperationTarget,
        running: currentOperationRunning,
        lastError: currentOperationLastError
    })
    readonly property bool connecting: status === "Connecting" || (currentOperationRunning && currentOperationKind === "connect")
    readonly property bool busy: currentOperationRunning
    readonly property var destinations: [{ "name": "Fastest server", "value": null, "kind": "fastest" }]
        .concat(countries.map(name => ({ "name": name, "value": name, "kind": "country" })))
        .concat(groups.map(name => ({ "name": name, "value": name, "kind": "group" })))

    function beginOperation(kind, target) {
        currentOperationKind = kind || "";
        currentOperationTarget = target || "";
        currentOperationRunning = true;
        currentOperationLastError = "";
        root.tracer.trace("beginOperation", function() { return { kind: kind, target: target } });
    }

    function finishOperation(success, message) {
        currentOperationRunning = false;
        currentOperationLastError = success ? "" : (message || `${currentOperationKind || "operation"} failed`);
        root.tracer.trace("finishOperation", function() { return { kind: currentOperationKind, target: currentOperationTarget, success: success, error: currentOperationLastError } });
    }

    function parseList(text) {
        return (text || "")
            .split(/[\n,]+/)
            .map(item => item.trim())
            .filter(item => item.length > 0)
            .sort((a, b) => a.localeCompare(b));
    }

    function parseStatus(text) {
        const lines = (text || "").trim().split("\n");
        let newAvailable = false;
        let newConnected = false;
        let newStatus = "Disconnected";
        let newServer = "";
        let newHostname = "";
        let newIp = "";
        let newCountry = "";
        let newCity = "";
        let newTechnology = "";
        let newProtocol = "";
        let newPostQuantumVpn = "";
        let newTransfer = "";
        let newUptime = "";

        for (const line of lines) {
            const colonIdx = line.indexOf(":");
            if (colonIdx < 0) continue;

            const key = line.substring(0, colonIdx).trim();
            const value = line.substring(colonIdx + 1).trim();

            switch (key) {
            case "Status":
                newAvailable = true;
                newStatus = value;
                newConnected = value === "Connected";
                break;
            case "Server":
                newServer = value;
                break;
            case "Hostname":
                newHostname = value;
                break;
            case "IP":
                newIp = value;
                break;
            case "Country":
                newCountry = value;
                break;
            case "City":
                newCity = value;
                break;
            case "Current technology":
                newTechnology = value;
                break;
            case "Current protocol":
                newProtocol = value;
                break;
            case "Post-quantum VPN":
                newPostQuantumVpn = value;
                break;
            case "Transfer":
                newTransfer = value;
                break;
            case "Uptime":
                newUptime = value;
                break;
            }
        }

        root.available = newAvailable;
        root.connected = newConnected;
        // Periodic status polls can still show the old tunnel during a switch.
        // Only a status read requested after the connect command exits may settle it.
        if (root.awaitingConnectStatus && statusProcess.confirmsConnect) {
            root.awaitingConnectStatus = false;
            connectStatusDeadline.stop();
            if (newConnected) {
                root.dedicatedHostname = /^dedicated[ _]ip$/i.test(root.currentOperationTarget) ? newHostname : "";
            }
            root.finishOperation(newConnected, newConnected ? "" : qsTr("VPN connect did not complete"));
        }
        if (!newConnected || newHostname !== root.dedicatedHostname)
            root.dedicatedHostname = "";
        root.status = newStatus;
        root.server = newServer;
        root.hostname = newHostname;
        root.ip = newIp;
        root.country = newCountry;
        root.city = newCity;
        root.technology = newTechnology;
        root.protocol = newProtocol;
        root.postQuantumVpn = newPostQuantumVpn;
        root.transfer = newTransfer;
        root.uptime = newUptime;
        root.tracer.info("statusParsed", function() { return { connected: newConnected, status: newStatus, server: newServer, country: newCountry } });
    }

    function parseSettings(text) {
        const lines = (text || "").trim().split("\n");
        const newSettings = {};

        for (const line of lines) {
            const colonIdx = line.indexOf(":");
            if (colonIdx < 0) continue;

            const key = line.substring(0, colonIdx).trim();
            let value = line.substring(colonIdx + 1).trim();

            if (value === "enabled") value = true;
            else if (value === "disabled") value = false;

            newSettings[key] = value;
        }

        root.settings = newSettings;
    }

    function parseCountries(text) {
        root.countries = parseList(text);
    }

    function parseGroups(text) {
        root.groups = parseList(text);
    }

    function refreshStatus() {
        if (statusProcess.running)
            return;
        statusProcess.confirmsConnect = root.awaitingConnectStatus;
        statusProcess.exec({
            command: ["nordvpn", "status"]
        });
    }

    function refreshSettings() {
        settingsProcess.exec({
            command: ["nordvpn", "settings"]
        });
    }

    function refreshDestinations() {
        countriesProcess.exec({
            command: ["nordvpn", "countries"]
        });
        groupsProcess.exec({
            command: ["nordvpn", "groups"]
        });
    }

    readonly property bool managed: intentBackend === "managed"
    property string intentBackend: ""
    property bool desiredEnabled: false
    property string managedPhase: ""
    property string managedIssue: ""
    property string resolvedTarget: ""
    property int retrySeconds: 0
    readonly property var outstandingIntent: queuedIntent || pendingIntent
    readonly property bool effectiveRequested: outstandingIntent
        ? outstandingIntent[0] === "connect" : desiredEnabled
    property string desiredTarget: ""
    property var queuedIntent: null
    property int intentRevision: 0
    property int intentProbeRevision: 0
    property string desiredRevision: ""
    property string checkedRevision: ""
    property bool snapshotLive: false

    function managedCommand(args) {
        // Absence permits legacy use on machines without the Nix module.
        // An installed helper's failure must not bypass persisted intent.
        return ["sh", "-c",
            'if command -v phenix-vpn >/dev/null 2>&1; then phenix-vpn "$@" || exit 1; else exit 125; fi',
            "phenix-vpn"].concat(args);
    }

    function parseIntent(text) {
        try {
            return applyIntent(JSON.parse(text));
        } catch (error) {
            return false;
        }
    }

    function applyIntent(data) {
        if (!data || typeof data.enabled !== "boolean" || typeof data.target !== "string")
            return false;
        root.desiredRevision = data.revision || "";
        root.desiredEnabled = data.enabled;
        root.desiredTarget = data.target;
        root.resolvedTarget = data.resolvedTarget || data.target;
        const oldPhase = root.managedPhase;
        root.managedPhase = data.phase || "";
        if (oldPhase === "sign-in" && root.managedPhase !== "sign-in")
            root.refreshDestinations();
        root.managedIssue = data.issue || "";
        root.retrySeconds = Math.max(0, Number(data.retrySeconds) || 0);
        return true;
    }

    // The helper owns intent ordering. Never let a late file read undo a command.
    function acceptSnapshot(text) {
        if (!root.managed || root.outstandingIntent || intentProbe.running)
            return;
        let data;
        try { data = JSON.parse(text); } catch (error) { return; }
        if (!data || !data.revision || !Number.isFinite(data.publishedMs) || typeof data.details !== "string")
            return;
        const age = Math.max(0, Date.now() - data.publishedMs);
        // Older host modules repeat their status. Newer ones write each change once.
        const expires = !data.untilChange;
        if (expires && age >= 35000)
            return;
        if (data.revision !== root.desiredRevision) {
            // External CLI request, or an older snapshot awaiting reconciliation.
            if (data.revision !== root.checkedRevision) {
                root.checkedRevision = data.revision;
                root.refreshIntent();
            }
            return;
        }
        if (!applyIntent(data))
            return;
        root.checkedRevision = "";
        root.snapshotLive = true;
        root.retrySeconds = Math.max(0, root.retrySeconds - Math.floor(age / 1000));
        root.parseStatus(data.details);
        if (expires) {
            heartbeat.interval = 35000 - age;
            heartbeat.restart();
        } else {
            heartbeat.stop();
        }
    }

    function refreshIntent() {
        if (!intentProbe.running && !intentControl.running && root.intentBackend !== "legacy") {
            root.intentProbeRevision = root.intentRevision;
            intentProbe.exec({ command: managedCommand(["intent"]) });
        }
    }

    function writeIntent(args) {
        if (intentControl.running || root.queuedIntent) {
            root.queuedIntent = args;
            return;
        }
        root.intentRevision += 1;
        pendingIntent = args;
        intentControl.exec({ command: managedCommand(args) });
    }

    property var pendingIntent: null

    function connect(destination, city) {
        if (intentBackend === "legacy") {
            connectDirect(destination, city);
            return;
        }
        const target = city ? String(destination) + "/" + String(city) : destination ? String(destination) : "";
        writeIntent(target ? ["connect", target] : ["connect"]);
    }

    function disconnect() {
        if (intentBackend === "legacy") {
            disconnectDirect();
            return;
        }
        writeIntent(["disconnect"]);
    }

    function connectDirect(destination, city) {
        if (root.currentOperationRunning) {
            root.tracer.warn("connect.alreadyRunning");
            return;
        }

        const destStr = city ? city + ", " + destination : destination ? String(destination) : "fastest";
        const command = ["nordvpn", "connect"];
        if (destination && destination !== "fastest" && destination !== "default")
            command.push(String(destination));
        if (city)
            command.push(city);

        beginOperation("connect", destStr);
        root.tracer.info("connect", function() { return { destination: destStr } });
        connectProcess.exec({
            command: command
        });
    }

    function disconnectDirect() {
        beginOperation("disconnect", "vpn");
        root.tracer.info("disconnect");
        disconnectProcess.exec({
            command: ["nordvpn", "disconnect"]
        });
    }

    function setSetting(key, value) {
        const strValue = value === true ? "enabled" : value === false ? "disabled" : String(value);
        beginOperation("set-profile", key);
        root.tracer.info("setSetting", function() { return { key: key, value: strValue } });
        setProcess.exec({
            command: ["nordvpn", "set", key, strValue]
        });
    }

    Component.onCompleted: {
        root.tracer.info("serviceStarting");
        root.refreshSettings();
        root.refreshDestinations();
        root.refreshIntent();
    }

    Process {
        id: intentProbe
        stdout: StdioCollector { id: intentProbeOutput; waitForEnd: true }
        onExited: function(exitCode) {
            if (root.intentProbeRevision !== root.intentRevision || intentControl.running || root.queuedIntent)
                return;
            root.intentBackend = exitCode === 125 ? "legacy" : "managed";
            if (exitCode === 0 && root.parseIntent(intentProbeOutput.text)) {
                snapshot.reload();
            } else if (exitCode === 125) {
                root.refreshStatus();
            } else {
                root.managedPhase = "unavailable";
            }
        }
    }

    Process {
        id: intentControl
        stdout: StdioCollector { id: intentControlOutput; waitForEnd: true }
        onExited: function(exitCode) {
            const args = root.pendingIntent;
            root.intentBackend = exitCode === 125 ? "legacy" : "managed";
            if (exitCode === 125) {
                if (args[0] === "disconnect") root.disconnectDirect();
                else {
                    const [destination, city] = (args[1] || "").split("/");
                    root.connectDirect(destination || null, city);
                }
            } else if (exitCode === 0 && root.parseIntent(intentControlOutput.text)) {
                root.currentOperationLastError = "";
            } else {
                root.currentOperationLastError = qsTr("Could not change VPN state");
            }
            root.pendingIntent = null;
            if (root.queuedIntent) {
                const next = root.queuedIntent;
                // Keep the queued state visible until the next process starts.
                Qt.callLater(() => {
                    const latest = root.queuedIntent || next;
                    root.queuedIntent = null;
                    root.writeIntent(latest);
                });
            } else if (root.managed)
                snapshot.reload();
        }
    }

    function signIn() {
        if (!signInProcess.running)
            signInProcess.exec({ command: ["nordvpn-gui"] });
    }

    Process {
        id: signInProcess
        onExited: function(exitCode) {
            if (exitCode !== 0)
                root.currentOperationLastError = qsTr("Could not open NordVPN. Open it from the apps menu to sign in.");
            root.refreshIntent();
        }
    }

    FileView {
        id: snapshot
        path: root.managed ? "/run/phenix-nordvpn/status.json" : ""
        printErrors: false
        watchChanges: root.managed
        onFileChanged: reload()
        onLoaded: root.acceptSnapshot(text())
    }

    Timer {
        id: heartbeat
        onTriggered: {
            root.snapshotLive = false;
            root.managedPhase = "unavailable";
            root.refreshIntent();
        }
    }

    Timer {
        interval: 1000
        repeat: true
        running: root.managed && root.managedPhase === "retrying" && root.retrySeconds > 0
        onTriggered: root.retrySeconds--
    }

    Process {
        id: statusProcess
        property bool confirmsConnect: false
        stdout: StdioCollector {
            waitForEnd: true
            onStreamFinished: root.parseStatus(text)
        }
        onExited: function(exitCode) {
            if (exitCode !== 0) {
                root.tracer.warn("statusProcess.exited", function() { return { exitCode: exitCode } });
                if (!root.available && !root.connecting)
                    root.available = false;
            }
        }
    }

    Process {
        id: settingsProcess
        stdout: StdioCollector {
            waitForEnd: true
            onStreamFinished: root.parseSettings(text)
        }
    }

    Process {
        id: countriesProcess
        stdout: StdioCollector {
            waitForEnd: true
            onStreamFinished: root.parseCountries(text)
        }
    }

    Process {
        id: groupsProcess
        stdout: StdioCollector {
            waitForEnd: true
            onStreamFinished: root.parseGroups(text)
        }
    }

    Process {
        id: connectProcess
        onExited: function(exitCode) {
            if (exitCode === 0) {
                root.awaitingConnectStatus = true;
                connectStatusDeadline.restart();
                root.refreshStatus();
            } else {
                root.finishOperation(false, `vpn connect failed (${exitCode})`);
            }
        }
    }

    Process {
        id: disconnectProcess
        onExited: function(exitCode) {
            if (exitCode === 0) {
                root.finishOperation(true, "");
                refreshDelay.restart();
            } else {
                root.finishOperation(false, `vpn disconnect failed (${exitCode})`);
            }
        }
    }

    Process {
        id: setProcess
        onExited: function(exitCode) {
            root.finishOperation(exitCode === 0, `vpn setting failed (${exitCode})`);
            if (exitCode === 0)
                settingsRefreshDelay.restart();
        }
    }

    Timer {
        id: pollTimer
        // Old host modules and unmanaged machines have no complete snapshot.
        interval: root.managed && ["working", "starting", "connecting", "disconnecting", "retrying"].includes(root.managedPhase) ? 1000 : 10000
        running: root.intentBackend === "legacy" || (root.managed && !root.snapshotLive)
        repeat: true
        onTriggered: {
            if (!root.managed || root.managedPhase === "connected")
                root.refreshStatus();
            root.refreshIntent();
        }
    }

    Timer {
        id: connectStatusDeadline
        interval: 6000
        onTriggered: {
            root.awaitingConnectStatus = false;
            root.finishOperation(false, qsTr("Couldn't verify the VPN connection"));
        }
    }

    Timer {
        id: connectingRefreshTimer
        interval: 1000
        running: !root.managed && root.connecting
        repeat: true
        onTriggered: root.refreshStatus()
    }

    Timer {
        id: refreshDelay
        interval: 1000
        onTriggered: root.refreshStatus()
    }

    Timer {
        id: settingsRefreshDelay
        interval: 1000
        onTriggered: root.refreshSettings()
    }
}
