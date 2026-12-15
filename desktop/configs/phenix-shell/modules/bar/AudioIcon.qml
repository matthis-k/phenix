import QtQuick
import qs.components
import qs.services
import "../../services/domains" as Model

StatusIcon {
    id: root
    required property Model.AudioDomain domain

    label: qsTr("Audio")
    iconName: root.domain.glyph

    hoverStatus: root.domain.hoverStatus
    toolTipContent: root.domain.available && !root.domain.muted ? volumeSummary : null
    Component {
        id: volumeSummary
        TooltipGauge {
            objectName: "audioTooltipContent"
            percent: root.domain.value
            label: qsTr("Volume · %1").arg(root.domain.outputDeviceName)
            accent: root.domain.value > 100 ? Config.styling.warning : root.domain.accent
        }
    }

    iconColor: domain.accent
    tabName: "audio"
}
