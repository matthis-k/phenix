import QtQuick
import QtQuick.Layouts
import qs.components
import qs.services
import "../../services/domains" as Model

StatusIcon {
    id: root
    required property Model.StatsDomain domain
    label: qsTr("System Monitor")
    iconName: root.domain.glyph
    hoverStatus: root.domain.hoverStatus
    toolTipContent: root.domain.cpu.sampleReady || root.domain.memory.sampleReady ? usageSummary : null
    Component {
        id: usageSummary
        RowLayout {
            objectName: "systemTooltipContent"
            spacing: Config.spacing.sm

            TooltipGauge {
                visible: root.domain.cpu.sampleReady
                percent: root.domain.cpu.percent
                label: qsTr("CPU")
                accent: root.domain.cpu.percent >= 90 ? Config.styling.critical
                    : root.domain.cpu.percent >= 70 ? Config.styling.warning : Config.colors.sky
            }

            TooltipGauge {
                visible: root.domain.memory.sampleReady
                percent: root.domain.memory.percent
                label: qsTr("Memory")
                accent: root.domain.memory.percent >= 90 ? Config.styling.critical
                    : root.domain.memory.percent >= 75 ? Config.styling.warning : Config.colors.mauve
            }
        }
    }

    iconColor: domain.accent
    tabName: "stats"
}
