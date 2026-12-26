import qs.components

StatusIcon {
    id: root
    required property BluetoothDomain domain
    label: qsTr("Bluetooth")
    iconName: root.domain.glyph
    hoverStatus: root.domain.hoverStatus
    iconColor: domain.accent
    tabName: "bluetooth"
}
