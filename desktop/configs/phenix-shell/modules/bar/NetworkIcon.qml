import QtQuick
import qs.services
import "../../services/domains" as Model

StatusIcon {
    id: root

    required property Model.NetworkDomain networkState
    label: networkState.indicatorLabel
    iconName: networkState.iconName
    hoverStatus: networkState.hoverStatus
    toolTipContent: networkState.showLinkSummary ? connectionSummary : null

    Component {
        id: connectionSummary
        TooltipNetworkStatus {
            network: root.networkState
            vpn: root.networkState.vpn
        }
    }

    iconColor: networkState.wifi.accent
    tabName: networkState.wifi.page
    overlayIconName: networkState.vpn.available ? networkState.vpn.glyph : ""
    overlayIconColor: networkState.vpn.accent
}
