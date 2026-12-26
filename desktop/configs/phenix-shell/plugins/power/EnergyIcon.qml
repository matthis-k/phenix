import QtQuick
import QtQuick.Layouts
import qs.components
import qs.services

StatusIcon {
    id: root
    required property EnergyDomain domain

    label: qsTr("Battery and Power")
    iconName: root.domain.glyph
    readonly property string chargeState: root.domain.chargeState
    readonly property string profileName: root.domain.profileLabel(root.domain.profile)
    hoverStatus: root.domain.hoverStatus
    toolTipContent: root.domain.hasBattery ? chargeSummary : null

    Component {
        id: chargeSummary
        ColumnLayout {
            objectName: "batteryTooltipContent"
            spacing: Config.spacing.xxs

            TooltipGauge {
                Layout.fillWidth: true
                percent: root.domain.batteryPercent
                label: root.chargeState
                accent: root.domain.batteryAccent
            }

            Text {
                Layout.fillWidth: true
                text: root.profileName
                textFormat: Text.PlainText
                color: Config.styling.text2
                font.pixelSize: 11
                elide: Text.ElideRight
            }
        }
    }
    iconColor: domain.accent
    tabName: "energy"
}
