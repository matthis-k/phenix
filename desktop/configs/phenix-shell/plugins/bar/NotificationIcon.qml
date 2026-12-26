import qs.components
import qs.services
import "../../services/domains" as Model

StatusIcon {
    id: root
    required property Model.NotificationsDomain domain
    label: qsTr("Notifications")
    iconName: root.domain.glyph
    fallbackIconName: root.domain.checked ? "notifications-disabled-symbolic" : "preferences-system-notifications-symbolic"
    badgeText: root.domain.badgeText
    badgeColor: root.domain.hasCritical ? Config.styling.critical : Config.styling.primaryAccent
    hoverStatus: root.domain.hoverStatus
    iconColor: domain.accent
    tabName: "notifications"
}
