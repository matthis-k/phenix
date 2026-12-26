import QtQuick
import Quickshell
import qs.components
import qs.services
import "../../services/domains" as Model

StatusIcon {
    id: root
    required property Model.EnergyDomain domain
    visible: root.domain.hasBattery

    iconName: root.domain.glyph
    iconColor: root.domain.batteryAccent
    tabName: "energy"
}