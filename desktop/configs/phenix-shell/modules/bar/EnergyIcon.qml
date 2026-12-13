import QtQuick
import QtQuick.Layouts
import qs.components
import qs.services

StatusIcon {
    id: root
    visible: PowerService.hasBattery

    statusGlyph: PowerService.charging ? "battery-charge"
        : "battery-" + Math.min(4, Math.max(0, Math.ceil((PowerService.batteryPercent || 0) / 25)))
    label: qsTr("Battery and Power")
    iconName: PowerService.iconName
    readonly property string chargeState: PowerService.charging
        ? PowerService.formatDuration(PowerService.timeToFull, qsTr("Full in ")) || qsTr("Charging")
        : PowerService.onBattery
            ? PowerService.formatDuration(PowerService.timeToEmpty, qsTr("Empty in ")) || qsTr("On battery")
            : qsTr("Plugged in")
    readonly property string profileName: PowerService.profileLabel(PowerService.profile)
    hoverStatus: qsTr("%1% · %2").arg(PowerService.batteryPercent).arg(chargeState) + "\n" + profileName
    toolTipContent: PowerService.hasBattery ? chargeSummary : null

    Component {
        id: chargeSummary
        ColumnLayout {
            objectName: "batteryTooltipContent"
            spacing: Config.spacing.xxs

            TooltipGauge {
                Layout.fillWidth: true
                percent: PowerService.batteryPercent
                label: root.chargeState
                accent: PowerService.iconColor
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
    tabName: "energy"
}
