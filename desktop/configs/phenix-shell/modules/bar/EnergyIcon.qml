import qs.services

StatusIcon {
    id: root
    visible: PowerService.hasBattery

    label: qsTr("Battery and Power")
    iconName: PowerService.iconName
    iconColor: PowerService.iconColor
    hoverStatus: PowerService.statusText + "\n" + PowerService.profileLabel(PowerService.profile)
    tabName: "energy"
}
