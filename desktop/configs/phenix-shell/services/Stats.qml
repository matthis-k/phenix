pragma Singleton
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtCore
import Quickshell
import Quickshell.Io
import Quickshell.Services.UPower
import qs.components
import qs.services

Singleton {
    id: root

    readonly property var backend: root

    Component.onDestruction: {
        cpuTimer.running = false;
        memoryTimer.running = false;
        diskTimer.running = false;
        networkTimer.running = false;
        gpuTimer.running = false;
    }

    property UPowerDevice battery: UPower.displayDevice
    readonly property bool hasBattery: battery?.isLaptopBattery === true
    readonly property bool cpuSampleReady: _hasCpuDelta
    readonly property bool memorySampleReady: memoryTotalMiB > 0
    property real cpuPercent: 0
    property real memoryPercent: 0
    property real swapPercent: 0
    property real rootDiskPercent: 0
    property real rxBytesPerSecond: 0
    property real txBytesPerSecond: 0
    property real vpnRxBytesPerSecond: 0
    property real vpnTxBytesPerSecond: 0
    property int memoryUsedMiB: 0
    property int memoryTotalMiB: 0
    property int swapUsedMiB: 0
    property int swapTotalMiB: 0
    property bool physicalRatesAvailable: false
    property bool vpnRatesAvailable: false
    property string primaryInterface: ""
    property string vpnInterface: ""
    property var diskPartitions: []
    property int graphRevision: 0
    property int cpuRevision: 0
    property var cpuCorePercents: []
    property real gpuVramUsedMiB: 0
    property real gpuVramTotalMiB: 0
    property real gpuVramPercent: 0
    property real gpuUtilPercent: 0
    property string gpuName: ""
    property bool gpuAvailable: false
    property bool gpuHistoryAvailable: true
    property bool cpuHistoryAvailable: true
    property bool memoryHistoryAvailable: true

    readonly property string state: {
        if (cpuPercent >= 90 || memoryPercent >= 90) return "critical";
        if (cpuPercent >= 70 || memoryPercent >= 75) return "warning";
        return "normal";
    }

    readonly property string iconName: (cpuSampleReady && cpuPercent >= 70)
        || (memorySampleReady && memoryPercent >= 75)
        ? "dialog-warning-symbolic" : "utilities-system-monitor-symbolic"
    readonly property color iconColor: {
        if (cpuPercent >= 90 || memoryPercent >= 90) return Config.styling.critical;
        if (cpuPercent >= 70 || memoryPercent >= 75) return Config.styling.warning;
        return Config.styling.text0;
    }

    readonly property string label: "System Stats"
    readonly property string statusText: `CPU ${Math.round(cpuPercent)}% · RAM ${Math.round(memoryPercent)}%`

    readonly property var presentation: {
        return {
            icon: root.iconName,
            color: root.iconColor,
            label: root.label,
            status: root.statusText,
            state: root.state,
            cpuPercent: root.cpuPercent,
            memoryPercent: root.memoryPercent
        };
    }

    readonly property var summary: {
        return {
            cpuPercent: root.cpuPercent,
            memoryPercent: root.memoryPercent,
            swapPercent: root.swapPercent,
            rootDiskPercent: root.rootDiskPercent,
            gpuAvailable: root.gpuAvailable,
            gpuUtilPercent: root.gpuUtilPercent,
            gpuVramPercent: root.gpuVramPercent,
            rxBytesPerSecond: root.rxBytesPerSecond,
            txBytesPerSecond: root.txBytesPerSecond
        };
    }

    // Everything below is preserved from the original implementation

    property string _statsCacheDir: _localPath(StandardPaths.writableLocation(StandardPaths.CacheLocation)) + "/phenix-shell/stats"

    function _localPath(location) {
        return String(location).replace(/^file:(\/\/)?/, "");
    }

    Process {
        id: _persistProcess
        stdout: StdioCollector { waitForEnd: true }
        stderr: StdioCollector { waitForEnd: true }
    }

    Process {
        id: _loadCpuProcess
        stdout: StdioCollector {
            waitForEnd: true
            onStreamFinished: {
                try {
                    const data = _flatSeriesData(JSON.parse(text));
                    if (Array.isArray(data) && data.length > 0)
                        cpuGraphCollector.replaceRawData(data);
                } catch (e) {}
            }
        }
    }

    Process {
        id: _loadMemoryProcess
        stdout: StdioCollector {
            waitForEnd: true
            onStreamFinished: {
                try {
                    const data = _flatSeriesData(JSON.parse(text));
                    if (Array.isArray(data) && data.length > 0)
                        memoryGraphCollector.replaceRawData(data);
                } catch (e) {}
            }
        }
    }

    Process {
        id: _loadBatteryProcess
        stdout: StdioCollector {
            waitForEnd: true
            onStreamFinished: {
                try {
                    const data = _flatSeriesData(JSON.parse(text));
                    if (Array.isArray(data) && data.length > 0)
                        batteryGraphCollector.replaceRawData(data);
                } catch (e) {}
            }
        }
    }

    Process {
        id: _loadGpuProcess
        stdout: StdioCollector {
            waitForEnd: true
            onStreamFinished: {
                try {
                    const data = _flatSeriesData(JSON.parse(text));
                    if (Array.isArray(data) && data.length > 0)
                        gpuGraphCollector.replaceRawData(data);
                } catch (e) {}
            }
        }
    }

    Component.onCompleted: {
        _loadCpuProcess.exec({
            command: ["sh", "-c", "mkdir -p \"$1\" && cat \"$1/$2\" 2>/dev/null || echo \"[]\"", "sh", _statsCacheDir, "cpu.json"]
        });
        _loadMemoryProcess.exec({
            command: ["sh", "-c", "mkdir -p \"$1\" && cat \"$1/$2\" 2>/dev/null || echo \"[]\"", "sh", _statsCacheDir, "memory.json"]
        });
        _loadBatteryProcess.exec({
            command: ["sh", "-c", "mkdir -p \"$1\" && cat \"$1/$2\" 2>/dev/null || echo \"[]\"", "sh", _statsCacheDir, "battery.json"]
        });
        _loadGpuProcess.exec({
            command: ["sh", "-c", "mkdir -p \"$1\" && cat \"$1/$2\" 2>/dev/null || echo \"[]\"", "sh", _statsCacheDir, "gpu.json"]
        });
    }

    function _writeJson(filename, data) {
        const json = JSON.stringify(_flatSeriesData(data));
        _persistProcess.exec({
            command: ["sh", "-c", "mkdir -p \"$1\" && printf '%s' \"$2\" > \"$1/$3\"", "sh", _statsCacheDir, json, filename]
        });
    }

    function _flatSeriesData(data) {
        const result = [];
        if (!Array.isArray(data))
            return result;

        for (let i = 0; i < data.length; i++) {
            let point = data[i];
            while (point && point.raw && point.raw.x !== undefined && point.raw.y !== undefined)
                point = point.raw;
            if (!point || point.x === undefined || point.y === undefined)
                continue;

            result.push({
                x: point.x,
                y: point.y,
                series: point.series || point.name || ""
            });
        }
        return result;
    }

    property TimedDataCollector cpuGraphCollector: TimedDataCollector {
        running: true
        xWindow: 120000
        sampleInterval: 2000
        persistFilename: "cpu.json"
        persistEvery: 10

        collect: function () {
            if (!root.cpuHistoryAvailable || !root._hasCpuDelta)
                return null;

            const x = Date.now();
            const points = [
                {
                    x: x,
                    y: root.cpuPercent,
                    series: "avg"
                }
            ];
            for (let i = 0; i < root.cpuCorePercents.length; i++) {
                points.push({
                    x: x,
                    y: root.cpuCorePercents[i],
                    series: `core${i}`
                });
            }
            return points;
        }

        onCollected: {
            root.graphRevision++;
        }

        onPersistReady: function (filename, data) {
            root._writeJson(filename, data);
        }
    }

    property TimedDataCollector memoryGraphCollector: TimedDataCollector {
        running: true
        xWindow: 300000
        sampleInterval: 10000
        persistFilename: "memory.json"
        persistEvery: 10

        collect: function () {
            if (!root.memoryHistoryAvailable || root.memoryTotalMiB <= 0)
                return null;
            const x = Date.now();
            return [
                {
                    x: x,
                    y: root.memoryPercent,
                    series: "RAM"
                },
                {
                    x: x,
                    y: root.swapTotalMiB > 0 ? root.swapPercent : 0,
                    series: "Swap"
                }
            ];
        }

        onCollected: {
            root.graphRevision++;
        }

        onPersistReady: function (filename, data) {
            root._writeJson(filename, data);
        }
    }

    property TimedDataCollector batteryGraphCollector: TimedDataCollector {
        running: true
        xWindow: 18000000
        sampleInterval: 300000
        persistFilename: "battery.json"
        persistEvery: 10

        collect: function () {
            if (!root.battery || root.battery.isLaptopBattery !== true)
                return null;

            return [{
                x: Date.now(),
                y: Math.round((root.battery.percentage || 0) * 100),
                series: "Battery"
            }];
        }

        onCollected: {
            root.graphRevision++;
        }

        onPersistReady: function (filename, data) {
            root._writeJson(filename, data);
        }
    }

    property TimedDataCollector gpuGraphCollector: TimedDataCollector {
        running: true
        xWindow: 120000
        sampleInterval: 2000
        persistFilename: "gpu.json"
        persistEvery: 10

        collect: function () {
            if (!root.gpuAvailable || !root.gpuHistoryAvailable)
                return null;

            const x = Date.now();
            return [
                {
                    x: x,
                    y: root.gpuVramPercent,
                    series: "VRAM"
                },
                {
                    x: x,
                    y: root.gpuUtilPercent,
                    series: "GPU"
                }
            ];
        }

        onCollected: {
            root.graphRevision++;
        }

        onPersistReady: function (filename, data) {
            root._writeJson(filename, data);
        }
    }

    property real _lastCpuTotal: 0
    property real _lastCpuIdle: 0
    property bool _hasCpuDelta: false
    property real _lastRxBytes: 0
    property real _lastTxBytes: 0
    property double _lastSampleMs: 0
    property real _lastVpnRxBytes: 0
    property real _lastVpnTxBytes: 0
    property double _lastVpnSampleMs: 0
    property string _lastPrimaryInterface: ""
    property string _lastVpnInterface: ""
    property var _lastCpuCoreTotals: []
    property var _lastCpuCoreIdles: []

    function calculateCpuGraphSeries() {
        const _ = graphRevision;
        const series = [
            {
                name: "avg",
                collector: cpuGraphCollector,
                visible: true,
                z: cpuCorePercents.length
            }
        ];
        for (let i = 0; i < cpuCorePercents.length; i++)
            series.push({
                name: `core${i}`,
                collector: cpuGraphCollector,
                visible: false,
                z: i
            });
        return series;
    }

    function calculateMemoryGraphSeries() {
        const _ = graphRevision;
        return [
            {
                name: "RAM",
                collector: memoryGraphCollector,
                visible: true
            },
            {
                name: "Swap",
                collector: memoryGraphCollector,
                visible: true
            }
        ];
    }

    function calculateBatteryGraphSeries() {
        const _ = graphRevision;
        return [
            {
                name: "Battery",
                collector: batteryGraphCollector,
                visible: true
            }
        ];
    }

    function calculateGpuGraphSeries() {
        const _ = graphRevision;
        return [
            {
                name: "VRAM",
                collector: gpuGraphCollector,
                visible: true
            },
            {
                name: "GPU",
                collector: gpuGraphCollector,
                visible: true
            }
        ];
    }


    // Keep bar and graph history live. procfs counters do not emit file changes.
    FileView {
        id: cpuFile
        path: "/proc/stat"
        preload: true
        onLoaded: root.applyCpuSample(text())
        onLoadFailed: root.cpuHistoryAvailable = false
    }

    FileView {
        id: memoryFile
        path: "/proc/meminfo"
        preload: true
        onLoaded: root.applyMemorySample(text())
        onLoadFailed: root.memoryHistoryAvailable = false
    }

    property Process diskCollectorProcess: Process {
        stdout: StdioCollector {
            waitForEnd: true
            onStreamFinished: root.applyDiskSample(text)
        }
    }

    FileView {
        id: networkFile
        path: "/proc/net/dev"
        onLoaded: root.applyNetworkSample(text())
        onLoadFailed: root.applyNetworkSample("")
    }

    Process {
        command: ["sh", "-c", "command -v nvidia-smi >/dev/null"]
        running: true
        onExited: exitCode => { if (exitCode === 0) root.gpuTimer.start(); }
    }

    property Process gpuCollectorProcess: Process {
        stdout: StdioCollector {
            waitForEnd: true
            onStreamFinished: root.applyGpuSample(text)
        }
    }

    property Timer cpuTimer: Timer {
        interval: 1000
        running: true
        repeat: true
        onTriggered: cpuFile.reload()
    }

    property Timer memoryTimer: Timer {
        interval: 5000
        running: true
        repeat: true
        onTriggered: memoryFile.reload()
    }

    property Timer diskTimer: Timer {
        interval: 10000
        running: true
        repeat: true
        triggeredOnStart: true
        onTriggered: root.refreshDisk()
    }

    property Timer networkTimer: Timer {
        interval: 2000
        running: true
        repeat: true
        triggeredOnStart: true
        onTriggered: root.refreshNetwork()
    }

    property Timer gpuTimer: Timer {
        interval: 1000
        repeat: true
        triggeredOnStart: true
        onTriggered: root.refreshGpu()
    }

    function applyCpuSample(text) {
        let valid = false;
        const nextCorePercents = Array.isArray(cpuCorePercents)
            ? cpuCorePercents.slice()
            : [];
        let coresUpdated = false;

        for (const line of text.split("\n")) {
            if (!line.startsWith("cpu"))
                break;
            const parts = line.trim().split(/\s+/);
            if (parts.length < 9)
                continue;

            const key = parts[0];
            // Guest time is already counted in user/nice. Idle includes iowait.
            let total = 0;
            for (let i = 1; i <= 8; ++i)
                total += Number(parts[i]);
            const idle = Number(parts[4]) + Number(parts[5]);
            if (!Number.isFinite(total) || total <= 0)
                continue;
            const aggregate = key === "cpu";
            const index = Number(key.slice(3));
            const previous = aggregate ? _lastCpuTotal : _lastCpuCoreTotals[index];
            const previousIdle = aggregate ? _lastCpuIdle : _lastCpuCoreIdles[index];
            const delta = total - previous;
            const ready = previous > 0 && delta > 0;
            const percent = ready ? Math.max(0, Math.min(100, 100 * (1 - (idle - previousIdle) / delta))) : 0;
            if (aggregate) {
                valid = true;
                if (ready) {
                    cpuPercent = percent;
                    _hasCpuDelta = true;
                }
                _lastCpuTotal = total;
                _lastCpuIdle = idle;
            } else {
                if (previous > 0) {
                    nextCorePercents[index] = percent;
                    coresUpdated = true;
                }
                _lastCpuCoreTotals[index] = total;
                _lastCpuCoreIdles[index] = idle;
            }
        }

        cpuHistoryAvailable = valid;
        if (coresUpdated)
            cpuCorePercents = nextCorePercents;
        cpuRevision++;
    }

    function applyMemorySample(text) {
        const values = {};
        for (const line of text.split("\n")) {
            const match = /^(MemTotal|MemAvailable|SwapTotal|SwapFree):\s+(\d+)/.exec(line);
            if (match)
                values[match[1]] = Number(match[2]);
        }
        const used = values.MemTotal - values.MemAvailable;
        memoryHistoryAvailable = values.MemTotal > 0 && used >= 0;
        if (!memoryHistoryAvailable)
            return;
        memoryUsedMiB = Math.round(used / 1024);
        memoryTotalMiB = Math.round(values.MemTotal / 1024);
        memoryPercent = used / values.MemTotal * 100;
        const swap = values.SwapTotal - values.SwapFree;
        if (swap >= 0) {
            swapUsedMiB = Math.round(swap / 1024);
            swapTotalMiB = Math.round(values.SwapTotal / 1024);
            swapPercent = values.SwapTotal > 0 ? swap / values.SwapTotal * 100 : 0;
        }
    }

    function applyDiskSample(text) {
        const lines = (text || "").trim().split(/\n+/);
        const newPartitions = [];
        for (const line of lines) {
            const parts = line.trim().split(/\s+/);
            if (parts.length >= 6 && parts[0].startsWith("/dev/")) {
                const mountPoint = parts.slice(5).join(" ");
                const usedKiB = parseFloat(parts[2]);
                const totalKiB = parseFloat(parts[1]);
                if (!isNaN(usedKiB) && !isNaN(totalKiB) && totalKiB > 0) {
                    const percent = (usedKiB / totalKiB) * 100;
                    newPartitions.push({
                        mount: mountPoint,
                        usedGiB: Math.round(usedKiB / (1024 * 1024)),
                        totalGiB: Math.round(totalKiB / (1024 * 1024)),
                        percent: Math.round(percent)
                    });
                    if (mountPoint === "/")
                        rootDiskPercent = (usedKiB / totalKiB) * 100;
                }
            }
        }
        diskPartitions = newPartitions;
    }

    function applyNetworkSample(text) {
        const sampleTime = Date.now();
        const interfaces = NetworkInterfaces.interfaces;
        const tunnel = /^(nordtun|nordlynx|wg|tun|tap|vpn)/;
        const vpn = interfaces.find(i => tunnel.test(i.name) && ["up", "unknown"].includes(i.state));
        const preferred = NetworkInterfaces.activeInterface();
        const physical = preferred && ["up", "unknown"].includes(preferred.state) ? preferred
            : interfaces.find(i => i.state === "up" && !tunnel.test(i.name));
        const lines = (text || "").trim().split(/\n+/);
        let physicalRead = false;
        let vpnRead = false;
        for (const line of lines) {
            const colon = line.lastIndexOf(":");
            const iface = line.slice(0, colon).trim();
            if (colon < 0 || (iface !== physical?.name && iface !== vpn?.name))
                continue;
            const parts = line.slice(colon + 1).trim().split(/\s+/);
            const rxBytes = Number(parts[0]);
            const txBytes = Number(parts[8]);
            if (!Number.isFinite(rxBytes) || !Number.isFinite(txBytes) || rxBytes < 0 || txBytes < 0)
                continue;

            if (iface === physical?.name) {
                physicalRead = true;
                const sameInterface = iface !== "" && iface === root._lastPrimaryInterface;
                const elapsedSeconds = sameInterface && root._lastSampleMs > 0
                    ? Math.max((sampleTime - root._lastSampleMs) / 1000, 0.001)
                    : 0;
                root.primaryInterface = iface;
                root.physicalRatesAvailable = elapsedSeconds > 0 && rxBytes >= root._lastRxBytes && txBytes >= root._lastTxBytes;
                root.rxBytesPerSecond = elapsedSeconds > 0
                    ? Math.max(0, (rxBytes - root._lastRxBytes) / elapsedSeconds)
                    : 0;
                root.txBytesPerSecond = elapsedSeconds > 0
                    ? Math.max(0, (txBytes - root._lastTxBytes) / elapsedSeconds)
                    : 0;
                root._lastPrimaryInterface = iface;
                root._lastRxBytes = rxBytes;
                root._lastTxBytes = txBytes;
                root._lastSampleMs = sampleTime;
            } else {
                vpnRead = true;
                const sameInterface = iface !== "" && iface === root._lastVpnInterface;
                const elapsedSeconds = sameInterface && root._lastVpnSampleMs > 0
                    ? Math.max((sampleTime - root._lastVpnSampleMs) / 1000, 0.001)
                    : 0;
                root.vpnInterface = iface;
                root.vpnRatesAvailable = elapsedSeconds > 0 && rxBytes >= root._lastVpnRxBytes && txBytes >= root._lastVpnTxBytes;
                root.vpnRxBytesPerSecond = elapsedSeconds > 0
                    ? Math.max(0, (rxBytes - root._lastVpnRxBytes) / elapsedSeconds)
                    : 0;
                root.vpnTxBytesPerSecond = elapsedSeconds > 0
                    ? Math.max(0, (txBytes - root._lastVpnTxBytes) / elapsedSeconds)
                    : 0;
                root._lastVpnInterface = iface;
                root._lastVpnRxBytes = rxBytes;
                root._lastVpnTxBytes = txBytes;
                root._lastVpnSampleMs = sampleTime;
            }
        }

        if (!physicalRead) {
            root.primaryInterface = "";
            root.physicalRatesAvailable = false;
            root.rxBytesPerSecond = 0;
            root.txBytesPerSecond = 0;
            root._lastPrimaryInterface = "";
            root._lastSampleMs = 0;
        }
        if (!vpnRead) {
            root.vpnRatesAvailable = false;
            root.vpnInterface = "";
            root.vpnRxBytesPerSecond = 0;
            root.vpnTxBytesPerSecond = 0;
            root._lastVpnInterface = "";
            root._lastVpnSampleMs = 0;
        }
    }

    function applyGpuSample(text) {
        const parts = (text || "").trim().split("\n", 1)[0].split(",");
        if (parts.length >= 4) {
            const name = parts[0].trim();
            const vramUsed = parseFloat(parts[1]);
            const vramTotal = parseFloat(parts[2]);
            const util = parseFloat(parts[3]);

            if (!isNaN(vramUsed) && !isNaN(vramTotal) && vramTotal > 0) {
                gpuName = name;
                gpuVramUsedMiB = Math.round(vramUsed);
                gpuVramTotalMiB = Math.round(vramTotal);
                gpuVramPercent = (vramUsed / vramTotal) * 100;
                gpuUtilPercent = isNaN(util) ? 0 : util;
                gpuAvailable = true;
                gpuHistoryAvailable = true;
                return;
            }
        }
        gpuHistoryAvailable = false;
    }

    function refreshDisk() {
        if (!diskCollectorProcess.running)
            diskCollectorProcess.exec({ command: ["df", "-Pk"] });
    }

    function refreshNetwork() {
        networkFile.reload();
    }

    function refreshGpu() {
        if (!gpuCollectorProcess.running)
            gpuCollectorProcess.exec({ command: ["nvidia-smi", "--query-gpu=name,memory.used,memory.total,utilization.gpu", "--format=csv,noheader,nounits"] });
    }
}
