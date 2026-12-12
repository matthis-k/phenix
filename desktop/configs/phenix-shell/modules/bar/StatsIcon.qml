import qs.services

StatusIcon {
    id: root
    label: qsTr("System Monitor")
    iconName: "utilities-system-monitor-symbolic"
    iconColor: {
        if (Stats.cpuPercent >= 90 || Stats.memoryPercent >= 90)
            return Config.styling.critical;
        if (Stats.cpuPercent >= 70 || Stats.memoryPercent >= 75)
            return Config.styling.warning;
        return Config.styling.text0;
    }
    hoverStatus: qsTr("CPU: %1% · Memory: %2%").arg(Math.round(Stats.cpuPercent)).arg(Math.round(Stats.memoryPercent))
    tabName: "stats"
}
