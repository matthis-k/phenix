import qs.services

StatusIcon {
    id: root
    statusGlyph: "grid"
    label: qsTr("Quick Settings")
    iconName: "view-grid-symbolic"
    hoverStatus: root.active ? qsTr("Close quick settings") : qsTr("Open quick settings")
    tabName: "overview"
}
