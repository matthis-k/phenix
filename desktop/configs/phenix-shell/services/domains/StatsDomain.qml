pragma ComponentBehavior: Bound

import QtQuick
import qs.services

DashboardDomain {
    id: stats

    required property QtObject backend
    role: "stats"
    label: qsTr("System")
    pageTitle: qsTr("System stats")
    glyph: stats.backend.iconName
    fallbackGlyph: "preferences-system-symbolic"
    status: stats.backend.statusText
    accent: {
        if (stats.backend.cpuPercent >= 90 || stats.backend.memoryPercent >= 90) return Config.styling.critical;
        if (stats.backend.cpuPercent >= 70 || stats.backend.memoryPercent >= 75) return Config.styling.warning;
        return Config.styling.text0;
    }

    readonly property QtObject cpu: QtObject {
        readonly property bool sampleReady: stats.backend.cpuSampleReady
        readonly property real percent: stats.backend.cpuPercent
        readonly property var corePercents: stats.backend.cpuCorePercents
        readonly property int revision: stats.backend.cpuRevision
        readonly property bool historyAvailable: stats.backend.cpuHistoryAvailable
        function history() {
            const _ = stats.backend.graphRevision;
            return stats.backend.calculateCpuGraphSeries();
        }
    }

    readonly property QtObject memory: QtObject {
        readonly property bool sampleReady: stats.backend.memorySampleReady
        readonly property real percent: stats.backend.memoryPercent
        readonly property int usedMiB: stats.backend.memoryUsedMiB
        readonly property int totalMiB: stats.backend.memoryTotalMiB
        readonly property real swapPercent: stats.backend.swapPercent
        readonly property int swapUsedMiB: stats.backend.swapUsedMiB
        readonly property int swapTotalMiB: stats.backend.swapTotalMiB
        readonly property bool historyAvailable: stats.backend.memoryHistoryAvailable
        function history() {
            const _ = stats.backend.graphRevision;
            return stats.backend.calculateMemoryGraphSeries();
        }
    }

    readonly property QtObject gpu: QtObject {
        readonly property bool available: stats.backend.gpuAvailable
        readonly property string name: stats.backend.gpuName
        readonly property real utilPercent: stats.backend.gpuUtilPercent
        readonly property real vramPercent: stats.backend.gpuVramPercent
        readonly property real vramTotalMiB: stats.backend.gpuVramTotalMiB
        readonly property real vramUsedMiB: stats.backend.gpuVramUsedMiB
        readonly property bool historyAvailable: stats.backend.gpuHistoryAvailable
        function history() {
            const _ = stats.backend.graphRevision;
            return stats.backend.calculateGpuGraphSeries();
        }
    }

    readonly property QtObject storage: QtObject {
        readonly property var partitions: stats.backend.diskPartitions
        readonly property real rootPercent: stats.backend.rootDiskPercent
    }

    readonly property TrafficState traffic: TrafficState {
        physicalRatesAvailable: stats.backend.physicalRatesAvailable
        primaryInterface: stats.backend.primaryInterface
        rxBytesPerSecond: stats.backend.rxBytesPerSecond
        txBytesPerSecond: stats.backend.txBytesPerSecond
        vpnRatesAvailable: stats.backend.vpnRatesAvailable
        vpnRxBytesPerSecond: stats.backend.vpnRxBytesPerSecond
        vpnTxBytesPerSecond: stats.backend.vpnTxBytesPerSecond
    }

    readonly property string hoverStatus: {
        const readings = [];
        if (cpu.sampleReady) readings.push(qsTr("CPU: %1%").arg(Math.round(cpu.percent)));
        if (memory.sampleReady) readings.push(qsTr("Memory: %1%").arg(Math.round(memory.percent)));
        return readings.length ? readings.join(" · ") : qsTr("Reading system usage…");
    }
}
