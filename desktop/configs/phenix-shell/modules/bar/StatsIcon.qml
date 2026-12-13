import QtQuick
import QtQuick.Layouts
import qs.components
import qs.services

StatusIcon {
    id: root
    statusGlyph: (Stats.cpuSampleReady && Stats.cpuPercent >= 70) || (Stats.memorySampleReady && Stats.memoryPercent >= 75)
        ? "warning" : "stats"
    label: qsTr("System Monitor")
    iconName: "utilities-system-monitor-symbolic"
    hoverStatus: {
        const readings = [];
        if (Stats.cpuSampleReady) readings.push(qsTr("CPU: %1%").arg(Math.round(Stats.cpuPercent)));
        if (Stats.memorySampleReady) readings.push(qsTr("Memory: %1%").arg(Math.round(Stats.memoryPercent)));
        return readings.length ? readings.join(" · ") : qsTr("Reading system usage…");
    }
    toolTipContent: Stats.cpuSampleReady || Stats.memorySampleReady ? usageSummary : null
    Component {
        id: usageSummary
        RowLayout {
            objectName: "systemTooltipContent"
            spacing: Config.spacing.sm

            TooltipGauge {
                visible: Stats.cpuSampleReady
                percent: Stats.cpuPercent
                label: qsTr("CPU")
                accent: Stats.cpuPercent >= 90 ? Config.styling.critical
                    : Stats.cpuPercent >= 70 ? Config.styling.warning : Config.colors.sky
            }

            TooltipGauge {
                visible: Stats.memorySampleReady
                percent: Stats.memoryPercent
                label: qsTr("Memory")
                accent: Stats.memoryPercent >= 90 ? Config.styling.critical
                    : Stats.memoryPercent >= 75 ? Config.styling.warning : Config.colors.mauve
            }
        }
    }

    tabName: "stats"
}
