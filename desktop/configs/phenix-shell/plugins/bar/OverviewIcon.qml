import qs.components
import qs.services

StatusIcon {
    id: root
    label: qsTr("Quick Settings")
    iconName: "view-grid-symbolic"
    hoverStatus: root.active ? qsTr("Close quick settings") : qsTr("Open quick settings")
    tabName: "overview"
}
