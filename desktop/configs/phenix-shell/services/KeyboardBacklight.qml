pragma Singleton
pragma ComponentBehavior: Bound

import QtQuick
import Quickshell
import Quickshell.Io
import qs.services

Singleton {
    id: root

    readonly property var tracer: Logger.scope("keyboard-backlight", { category: "keyboard-backlight" })
    readonly property var prof: Profiler.scope("keyboard-backlight", { category: "keyboard-backlight" })

    readonly property var backend: root

    property bool available: false
    property string source: ""
    property string target: ""
    property string brightnessPath: ""
    property int currentValue: 0
    property int maxValue: 0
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

    property int requestedValue: -1
    property int pendingValue: -1
    property int activeValue: -1
    property int requestRevision: 0
    property int probeRevision: -1
    readonly property int value: requestedValue >= 0 ? requestedValue : currentValue
    readonly property bool isToggle: available && maxValue === 1
    readonly property bool enabled: value > 0
    readonly property int observedPercent: available && maxValue > 0 ? Math.round((currentValue / maxValue) * 100) : 0
    readonly property int percent: available && maxValue > 0 ? Math.round((value / maxValue) * 100) : 0
    readonly property string iconName: {
        if (!available || percent <= 0)
            return "keyboard-brightness-off-symbolic";
        if (percent <= 50)
            return "keyboard-brightness-medium-symbolic";
        return "keyboard-brightness-high-symbolic";
    }
    readonly property color iconColor: !available ? Config.styling.text2
        : percent > 0 ? Config.colors.yellow : Config.styling.text1
    readonly property string label: qsTr("Keyboard backlight")

    readonly property string probeScript: [
        'p=""',
        'if command -v busctl >/dev/null 2>&1; then',
        '  out=$(busctl --system --allow-interactive-authorization=no --timeout=2 --no-pager call org.freedesktop.UPower /org/freedesktop/UPower org.freedesktop.UPower EnumerateKbdBacklights 2>/dev/null) || out=""',
        "  p=$(printf '%s\\n' \"$out\" | awk '{print $3}' | tr -d '\"')",
        '  if [ -z "$p" ]; then',
        '    legacy=/org/freedesktop/UPower/KbdBacklight',
        '    if busctl --system --allow-interactive-authorization=no --timeout=2 --no-pager call org.freedesktop.UPower "$legacy" org.freedesktop.UPower.KbdBacklight GetMaxBrightness >/dev/null 2>&1; then p="$legacy"; fi',
        '  fi',
        'fi',
        'if [ -n "$p" ]; then',
        '  iface=org.freedesktop.UPower.KbdBacklight',
        "  max=$(busctl --system --allow-interactive-authorization=no --timeout=2 --no-pager call org.freedesktop.UPower \"$p\" \"$iface\" GetMaxBrightness 2>/dev/null | awk '{print $2}')",
        "  cur=$(busctl --system --allow-interactive-authorization=no --timeout=2 --no-pager call org.freedesktop.UPower \"$p\" \"$iface\" GetBrightness 2>/dev/null | awk '{print $2}')",
        "  native=$(busctl --system --allow-interactive-authorization=no --timeout=2 --no-pager get-property org.freedesktop.UPower \"$p\" \"$iface\" NativePath 2>/dev/null | sed -n 's/^s \"//p' | tr -d '\"')",
        '  if [ -n "$cur" ] && [ -n "$max" ] && [ "$max" -gt 0 ] 2>/dev/null && [ "$cur" -ge 0 ] 2>/dev/null; then',
        "    printf 'upower|%s|%s|%s|%s\\n' \"$p\" \"$native\" \"$cur\" \"$max\"",
        '    exit 0',
        '  fi',
        'fi',
        'for dir in /sys/class/leds/*::kbd_backlight; do',
        '  [ -d "$dir" ] || continue',
        '  name=${dir##*/}',
        '  cur=$(cat "$dir/brightness" 2>/dev/null) || continue',
        '  max=$(cat "$dir/max_brightness" 2>/dev/null) || continue',
        "  printf 'leds|%s|%s|%s|%s\\n' \"$name\" \"$dir\" \"$cur\" \"$max\"",
        '  exit 0',
        'done',
        'exit 1'
    ].join("\n")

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

    function markUnavailable() {
        available = false;
        source = "";
        target = "";
        brightnessPath = "";
        currentValue = 0;
        maxValue = 0;
        requestedValue = -1;
        pendingValue = -1;
    }

    function applyProbe(text) {
        if (probeRevision !== requestRevision || activeValue >= 0 || pendingValue >= 0)
            return;
        const line = (text || "").trim().split(/\r?\n/)[0] || "";
        const parts = line.split("|");
        const upowerTarget = /^\/org\/freedesktop\/UPower\/KbdBacklight(?:\/[A-Za-z0-9_]+)?$/;
        const ledTarget = /^[A-Za-z0-9_.:@-]+$/;
        const fromUpower = parts[0] === "upower" && upowerTarget.test(parts[1] || "");
        const fromLeds = parts[0] === "leds" && ledTarget.test(parts[1] || "");
        if (parts.length !== 5 || (!fromUpower && !fromLeds) || (parts[2] && !/^\/sys\/[^\n|]+$/.test(parts[2]))) {
            markUnavailable();
            if (line) root.tracer.warn("applyProbe.invalidOutput", function() { return { text: text }; });
            return;
        }

        const current = parseInt(parts[3], 10);
        const max = parseInt(parts[4], 10);
        if (isNaN(current) || isNaN(max) || max <= 0 || current < 0 || current > max) {
            markUnavailable();
            root.tracer.warn("applyProbe.parseFailed", function() { return { current: current, max: max }; });
            return;
        }

        currentValue = current;
        maxValue = max;
        source = parts[0];
        target = parts[1];
        const base = (parts[2] || "").replace(/\/+$/, "");
        brightnessPath = base ? `${base}/brightness` : "";
        requestedValue = -1;
        available = true;
        root.tracer.debug("keyboardBacklightProbed", function() {
            return { source: root.source, target: root.target, current: current, max: max };
        });
    }

    function acceptObserved(value) {
        if (!available || !Number.isFinite(value) || value < 0 || value > maxValue)
            return;
        currentValue = value;
        if (activeValue < 0 && pendingValue < 0)
            requestedValue = -1;
    }

    function applyRead(text) {
        if (!available || source !== "upower" || brightnessPath || activeValue >= 0 || pendingValue >= 0)
            return;
        const parts = (text || "").trim().split(/\s+/);
        if (parts.length < 2 || parts[0] !== "i")
            return;
        const value = parseInt(parts[1], 10);
        if (!isNaN(value))
            acceptObserved(value);
    }

    function refresh() {
        if (activeValue >= 0 || pendingValue >= 0)
            return;
        if (probe.running || reader.running) {
            if (requestedValue >= 0)
                refreshDelay.restart();
            return;
        }
        if (available && brightnessPath) {
            level.reload();
            return;
        }
        if (available && source === "upower") {
            root.tracer.trace("refreshBrightness");
            reader.exec({
                command: [
                    "busctl", "--system", "--allow-interactive-authorization=no", "--timeout=2", "--no-pager",
                    "call", "org.freedesktop.UPower", target, "org.freedesktop.UPower.KbdBacklight", "GetBrightness"
                ]
            });
            return;
        }
        probeRevision = requestRevision;
        root.tracer.trace("probeKeyboardBacklight");
        probe.exec({ command: ["sh", "-c", root.probeScript] });
    }

    function setValue(targetValue) {
        if (!available) {
            root.tracer.warn("setValue.unavailable");
            return false;
        }

        const numeric = Number(targetValue);
        if (!Number.isFinite(numeric))
            return false;
        const clamped = Math.max(0, Math.min(maxValue, Math.round(numeric)));
        if (requestedValue === clamped)
            return true;
        requestedValue = clamped;
        pendingValue = clamped;
        requestRevision += 1;
        root.tracer.info("setValue", function() { return { target: clamped, max: root.maxValue }; });
        startPendingSet();
        return true;
    }

    function setEnabled(enabled) {
        return setValue(enabled ? maxValue : 0);
    }

    function startPendingSet() {
        if (activeValue >= 0 || pendingValue < 0 || setter.running)
            return;
        activeValue = pendingValue;
        pendingValue = -1;
        beginOperation("set-keyboard-backlight", `${activeValue}/${maxValue}`);
        if (source === "upower") {
            setter.exec({
                command: [
                    "busctl", "--system", "--allow-interactive-authorization=no", "--timeout=2", "--quiet",
                    "call", "org.freedesktop.UPower", target, "org.freedesktop.UPower.KbdBacklight",
                    "SetBrightness", "i", String(activeValue)
                ]
            });
        } else {
            setter.exec({
                command: ["brightnessctl", "-q", "-c", "leds", "-d", target, "set", String(activeValue)]
            });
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
                    && root.activeValue < 0 && root.pendingValue < 0)
                root.markUnavailable();
        }
    }

    Process {
        id: reader
        stdout: StdioCollector {
            waitForEnd: true
            onStreamFinished: root.applyRead(text)
        }
        onExited: function(exitCode) {
            if (exitCode !== 0 && root.available && root.source === "upower" && !root.brightnessPath
                    && root.activeValue < 0 && root.pendingValue < 0)
                root.markUnavailable();
        }
    }

    Process {
        id: setter
        onExited: function(exitCode) {
            root.activeValue = -1;
            if (root.pendingValue >= 0) {
                Qt.callLater(root.startPendingSet);
                return;
            }
            root.finishOperation(exitCode === 0, `set keyboard backlight failed (${exitCode})`);
            if (exitCode !== 0)
                root.requestedValue = -1;
            refreshDelay.restart();
        }
    }

    FileView {
        id: level
        path: root.available && root.brightnessPath ? root.brightnessPath : ""
        watchChanges: true
        printErrors: false
        onFileChanged: reload()
        onLoaded: {
            const value = parseInt(text(), 10);
            if (root.available && !probe.running && !reader.running
                    && root.activeValue < 0 && root.pendingValue < 0)
                root.acceptObserved(value);
        }
        onLoadFailed: if (path) root.markUnavailable()
    }

    Timer {
        interval: root.available ? 3000 : 15000
        running: true
        repeat: true
        triggeredOnStart: true
        onTriggered: root.refresh()
    }

    Timer {
        id: refreshDelay
        interval: 200
        onTriggered: root.refresh()
    }
}
