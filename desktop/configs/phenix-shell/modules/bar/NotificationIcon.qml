import qs.services

StatusIcon {
    id: root
    label: qsTr("Notifications")
    iconName: NotificationCenter.doNotDisturbEnabled ? "notifications-disabled-symbolic" : "notifications-symbolic"
    fallbackIconName: NotificationCenter.doNotDisturbEnabled ? "notifications-disabled-symbolic" : "preferences-system-notifications-symbolic"
    iconColor: {
        if (NotificationCenter.hasCritical)
            return Config.styling.critical;
        if (NotificationCenter.doNotDisturbEnabled)
            return Config.styling.warning;
        return Config.styling.text0;
    }
    badgeText: NotificationCenter.badgeText
    badgeColor: NotificationCenter.hasCritical ? Config.styling.critical : Config.styling.primaryAccent
    hoverStatus: {
        const count = NotificationCenter.count;
        const summary = count === 0 ? qsTr("No notifications") : count === 1 ? qsTr("1 notification")
            : qsTr("%1 notifications").arg(count);
        const urgent = NotificationCenter.criticalCount;
        const details = [];
        if (urgent) details.push(qsTr("%n urgent", "", urgent));
        if (NotificationCenter.doNotDisturbEnabled) details.push(qsTr("Do not disturb"));
        return details.length ? summary + "\n" + details.join(" · ") : summary;
    }
    tabName: "notifications"
}
