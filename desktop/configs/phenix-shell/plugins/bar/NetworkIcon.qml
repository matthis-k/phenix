import QtQuick
import qs.components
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
        }
    }

    iconColor: networkState.wifi.accent
    tabName: networkState.wifi.page
    // There is room for one mark on the icon. The tooltip lists every link.
    readonly property Model.NetworkLink overlayLink: networkState.links.find(link => link.available) ?? null
    overlayIconName: overlayLink?.glyph ?? ""
    overlayIconColor: overlayLink?.accent ?? "transparent"
}
