import qs.services
import "../../services/domains" as Model

StatusIcon {
    id: root
    required property Model.BluetoothDomain domain
    label: qsTr("Bluetooth")
    iconName: root.domain.glyph
    hoverStatus: root.domain.hoverStatus
    iconColor: domain.accent
    tabName: "bluetooth"
}
