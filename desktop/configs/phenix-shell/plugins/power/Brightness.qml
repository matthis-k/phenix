pragma Singleton
pragma ComponentBehavior: Bound

import QtQuick
import Quickshell
import Quickshell.Io
import qs.services

Singleton {
    id: root

    readonly property var tracer: Logger.scope("brightness", { category: "brightness" })
    readonly property var prof: Profiler.scope("brightness", { category: "brightness" })

    readonly property var backend: root

    property bool available: false
    property string backlight: ""
    property int currentValue: 0
    property int maxValue: 100
    property int step: 5
    property string currentOperationKind: ""
    property string currentOperationTarget: ""
    property bool currentOperationRunning: false
    property string currentOperationLastError: ""

    readonly property var operation: ({
        kind: currentOperationKind,
        target: currentOperationTarget,
        running: currentOperationRunning,
        lastError: currentOperationLastError
    })
    readonly property bool busy: currentOperationRunning

    property int requestedPercent: -1
    property int pendingPercent: -1
    property int activePercent: -1
    property int requestRevision: 0
    property int probeRevision: -1
    readonly property int observedPercent: available && maxValue > 0 ? Math.round((currentValue / maxValue) * 100) : 0
    readonly property int percent: requestedPercent >= 0 ? requestedPercent : observedPercent
    readonly property string iconName: {
        if (!available)
            return "display-brightness-off-symbolic";
        if (percent <= 0)
            return "display-brightness-off-symbolic";
        if (percent < 34)
            return "display-brightness-low-symbolic";
        if (percent < 67)
            return "display-brightness-medium-symbolic";
        return "display-brightness-high-symbolic";
    }

    readonly property color iconColor: !available ? Config.styling.text2
        : percent > 0 ? Config.colors.yellow : Config.styling.text1

    readonly property string state: {
        if (!available) return "unavailable";
        if (percent <= 0) return "off";
        if (percent < 34) return "low";
        if (percent < 67) return "medium";
        return "high";
    }

    readonly property string label: "Brightness"
    readonly property string statusText: available ? `${percent}%` : "Unavailable"

    readonly property var presentation: {
        return {
            icon: root.iconName,
            color: root.iconColor,
            label: root.label,
            status: root.statusText,
            state: root.state,
            available: root.available
        };
    }

    readonly property var control: {
        if (!root.available)
            return null;
        return {
            kind: "slider",
            target: "brightness",
            from: 0,
            to: 100,
            step: root.step,
            value: root.percent
        };
    }

    function beginOperation(kind, target) {
        currentOperationKind = kind || "";
        currentOperationTarget = target || "";
        currentOperationRunning = true;
        currentOperationLastError = "";
    }

    function finishOperation(success, message) {
        currentOperationRunning = false;
        currentOperationLastError = success ? "" : (message || `${currentOperationKind || "operation"} failed`);
    }

    function applyProbe(text) {
        if (probeRevision !== requestRevision || activePercent >= 0 || pendingPercent >= 0)
            return;
        const parts = (text || "").trim().split(",");
        if (parts.length !== 5 || parts[1] !== "backlight" || !/^[\w.:-]+$/.test(parts[0])) {
            available = false;
            requestedPercent = -1;
            root.tracer.warn("applyProbe.invalidOutput", function() { return { text: text } });
            return;
        }

        const current = parseInt(parts[2], 10);
        const max = parseInt(parts[4], 10);
        if (isNaN(current) || isNaN(max) || max <= 0) {
            available = false;
            requestedPercent = -1;
            root.tracer.warn("applyProbe.parseFailed", function() { return { current: current, max: max } });
            return;
        }

        currentValue = current;
        maxValue = max;
        backlight = parts[0];
        available = true;
        requestedPercent = -1;
        root.tracer.debug("brightnessProbed", function() { return { current: current, max: max, percent: root.percent } });
    }

    function refresh() {
        if (activePercent >= 0 || pendingPercent >= 0)
            return;
        if (probe.running) {
            if (requestedPercent >= 0)
                refreshDelay.restart();
            return;
        }
        probeRevision = requestRevision;
        root.tracer.trace("refresh");
        probe.exec({ command: ["brightnessctl", "-m", "-c", "backlight", "info"] });
    }

    function setPercent(targetPercent) {
        if (!available) {
            root.tracer.warn("setPercent.unavailable");
            return false;
        }

        const numeric = Number(targetPercent);
        if (!Number.isFinite(numeric))
            return false;
        const clamped = Math.max(0, Math.min(100, Math.round(numeric)));
        if (requestedPercent === clamped)
            return true;
        requestedPercent = clamped;
        pendingPercent = clamped;
        requestRevision += 1;
        root.tracer.info("setPercent", function() { return { target: clamped } });
        startPendingSet();
        return true;
    }

    function startPendingSet() {
        if (activePercent >= 0 || pendingPercent < 0 || setter.running)
            return;
        activePercent = pendingPercent;
        pendingPercent = -1;
        beginOperation("set-brightness", `${activePercent}%`);
        setter.exec({
            command: ["brightnessctl", "-q", "-n2", "-c", "backlight", "set", `${activePercent}%`]
        });
    }

    function adjust(delta) {
        root.tracer.debug("adjustBrightness", function() { return { delta: delta, current: root.percent } });
        setPercent(root.percent + delta);
    }

    function executePayload(payload) {
        if (!payload || payload.service !== "brightness") {
            if (payload) root.tracer.warn("executePayload.wrongService", function() { return { service: payload.service } });
            return false;
        }

        root.tracer.debug("executePayload", function() { return { op: payload.op } });
        switch (payload.op) {
        case "set":
            root.setPercent(Number(payload.value || 0));
            return true;
        case "adjust":
            root.adjust(Number(payload.delta || 0));
            return true;
        default:
            root.tracer.warn("executePayload.unknownOp", function() { return { op: payload.op } });
            return false;
        }
    }

    Process {
        id: probe
        stdout: StdioCollector {
            waitForEnd: true
            onStreamFinished: root.applyProbe(text)
        }
        onExited: function(exitCode) {
            if (exitCode !== 0 && root.probeRevision === root.requestRevision
                    && root.activePercent < 0 && root.pendingPercent < 0) {
                root.available = false;
                root.requestedPercent = -1;
            }
        }
    }

    Process {
        id: setter
        onExited: function(exitCode) {
            root.activePercent = -1;
            if (root.pendingPercent >= 0) {
                Qt.callLater(root.startPendingSet);
                return;
            }
            root.finishOperation(exitCode === 0, `set brightness failed (${exitCode})`);
            if (exitCode !== 0)
                root.requestedPercent = -1;
            refreshDelay.restart();
        }
    }

    FileView {
        id: level
        path: root.available && root.backlight ? `/sys/class/backlight/${root.backlight}/brightness` : ""
        watchChanges: true
        printErrors: false
        onFileChanged: reload()
        onLoaded: {
            const value = parseInt(text(), 10);
            if (root.available && !probe.running && root.requestedPercent < 0 && value >= 0 && value <= root.maxValue)
                root.currentValue = value;
        }
        onLoadFailed: if (path) root.available = false
    }

    // Some backlight drivers do not notify on firmware hotkeys.
    Timer {
        interval: root.available ? 3000 : 15000
        running: true
        repeat: true
        triggeredOnStart: true
        onTriggered: root.available ? level.reload() : root.refresh()
    }

    Timer {
        id: refreshDelay
        interval: 200
        onTriggered: root.refresh()
    }
}
