pragma ComponentBehavior: Bound

import QtQuick
import qs.services
import "../../services/domains" as Model
import Quickshell.Services.Notifications

Model.ToggleDomain {
    id: inbox

    required property QtObject backend
    role: "notifications"
    label: qsTr("DND")
    pageTitle: qsTr("Notifications")
    switchLabel: qsTr("Do Not Disturb")
    glyph: inbox.backend.iconName
    fallbackGlyph: "preferences-system-notifications-symbolic"
    checked: inbox.backend.doNotDisturbEnabled
    readonly property int count: inbox.backend.count
    status: qsTr("%1 active").arg(count)
    pageSubtitle: checked ? qsTr("Toasts paused") : ""
    accent: {
        if (inbox.backend.hasCritical) return Config.styling.critical;
        if (checked) return Config.styling.warning;
        return Config.styling.text0;
    }
    onToggleRequested: checked => inbox.backend.setDoNotDisturb(checked)
    alert: hasCritical ? 2 : 0
    readonly property bool hasCritical: inbox.backend.hasCritical
    readonly property int criticalCount: inbox.backend.criticalCount
    readonly property string badgeText: inbox.backend.badgeText
    function clearAll() { return inbox.backend.clearAll(); }
    function dismiss(notification) { return inbox.backend.dismiss(notification); }
    function presentationActions(notification) { return inbox.backend.presentationActions(notification); }
    function imageSource(notification) { return inbox.backend.imageSource(notification); }
    function urgencyColor(notification) { return inbox.backend.urgencyColor(notification); }
    function renderBody(body) { return inbox.backend.renderBody(body); }
    function invokeAction(notification, action, nativeWindow) { return inbox.backend.invokeAction(notification, action, nativeWindow); }
    function executePayload(payload) { return inbox.backend.executePayload(payload); }

    readonly property var ordered: {
        const items = inbox.backend.notifications.slice().reverse();
        return items.sort((a, b) => Number(isCritical(b)) - Number(isCritical(a)))
            .map(notification => ({ key: String(notification.id), notification }));
    }
    readonly property string emptyDescription: checked
        ? qsTr("Do Not Disturb is currently enabled.") : qsTr("You are all caught up.")

    function isCritical(notification) { return notification?.urgency === NotificationUrgency.Critical; }

    readonly property string hoverStatus: {
        const count = inbox.count;
        const summary = count === 0 ? qsTr("No notifications") : count === 1 ? qsTr("1 notification")
            : qsTr("%1 notifications").arg(count);
        const urgent = inbox.criticalCount;
        const details = [];
        if (urgent) details.push(qsTr("%n urgent", "", urgent));
        if (inbox.checked) details.push(qsTr("Do not disturb"));
        return details.length ? summary + "\n" + details.join(" · ") : summary;
    }
}
