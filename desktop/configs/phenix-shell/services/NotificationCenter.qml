pragma Singleton
pragma ComponentBehavior: Bound

import QtQuick
import Quickshell
import Quickshell.Services.Notifications
import qs.services

Singleton {
    id: root

    readonly property var tracer: Logger.scope("notificationCenter", { category: "notification" })
    readonly property var prof: Profiler.scope("notificationCenter", { category: "notification" })

    readonly property var backend: server

    property alias toastsEnabled: state.toastsEnabled
    readonly property bool doNotDisturbEnabled: !toastsEnabled
    readonly property bool doNotDisturb: !toastsEnabled
    readonly property var notifications: server.trackedNotifications.values || []
    readonly property int count: notifications.length
    readonly property int criticalCount: notifications.filter(notification => notification.urgency === NotificationUrgency.Critical).length
    readonly property bool hasCritical: criticalCount > 0
    readonly property bool hasUrgent: hasCritical
    readonly property int unreadCount: count
    readonly property string badgeText: count > 99 ? "99+" : (count > 0 ? `${count}` : "")

    readonly property string state: {
        if (hasCritical) return "critical";
        if (doNotDisturbEnabled) return "dnd";
        if (count > 0) return "active";
        return "clear";
    }

    readonly property string iconName: doNotDisturbEnabled ? "notifications-disabled-symbolic" : "notifications-symbolic"
    readonly property color iconColor: {
        if (hasCritical) return Config.styling.critical;
        if (doNotDisturbEnabled) return Config.styling.warning;
        return Config.styling.text0;
    }

    readonly property string label: "Notifications"
    readonly property string statusText: {
        if (doNotDisturbEnabled) return "Do Not Disturb";
        if (count === 1) return qsTr("1 active notification");
        if (count > 1) return qsTr("%1 active notifications").arg(count);
        return "No notifications";
    }

    readonly property var presentation: {
        return {
            icon: root.iconName,
            color: root.iconColor,
            label: root.label,
            status: root.statusText,
            state: root.state,
            count: root.count,
            unreadCount: root.unreadCount,
            hasUrgent: root.hasUrgent
        };
    }

    function dismiss(notification) {
        if (notification) {
            root.tracer.debug("dismiss", function() { return { appName: notification.appName } });
            notification.dismiss();
        }
    }

    function clearAll() {
        root.tracer.info("clearAll", function() { return { count: notifications.length } });
        for (const notification of notifications)
            notification.dismiss();
    }

    function canInvokeAction(action) {
        return !!action && (typeof action.invokeWithActivationToken === "function"
            || typeof action.invoke === "function");
    }

    function presentationActions(notification) {
        const actions = (notification?.actions || []).filter(root.canInvokeAction);
        const defaultAction = actions.find(action => action.identifier === "default");
        const named = actions.filter(action => action.identifier !== "default");
        const describe = (action, isDefault) => ({
            action: action,
            text: action.text || (isDefault ? qsTr("Open") : qsTr("Notification action")),
            isDefault: isDefault
        });
        const rows = named.map(action => describe(action, false));
        if (defaultAction) {
            const row = describe(defaultAction, true);
            // Keep distinct named actions even when the app reuses a label.
            if (rows.some(namedRow => namedRow.text === row.text))
                row.text = qsTr("Default: %1").arg(row.text);
            rows.unshift(row);
        }
        return rows;
    }

    function isCurrentAction(notification, action) {
        return !!notification && root.canInvokeAction(action)
            && root.notifications.includes(notification)
            && Array.prototype.includes.call(notification.actions, action);
    }

    function invokeAction(notification, action, nativeWindow) {
        if (!root.isCurrentAction(notification, action))
            return;

        if (typeof action.invokeWithActivationToken !== "function") {
            action.invoke();
            return;
        }

        DesktopActivation.request(nativeWindow, notification.desktopEntry || "", token => {
            // The token may arrive after the card or its action has disappeared.
            if (root.isCurrentAction(notification, action))
                action.invokeWithActivationToken(token);
        });
    }

    function urgencyColor(notification) {
        if (!notification)
            return Config.styling.text0;

        if (notification.urgency === NotificationUrgency.Critical)
            return Config.styling.critical;

        if (notification.urgency === NotificationUrgency.Low)
            return Config.styling.text2;

        return Config.styling.text0;
    }

    function normalizeImageLocation(value) {
        const text = String(value || "").trim();
        if (text === "")
            return "";
        if (/^[a-z][a-z0-9+.-]*:/i.test(text))
            return text;
        return text.startsWith("/") ? `file://${text}` : text;
    }

    function appIconCanBePreview(value) {
        const text = String(value || "").trim();
        if (text.startsWith("/"))
            return true;
        return /^(file|https?|data|qrc):/i.test(text);
    }

    function imageSource(notification) {
        if (!notification)
            return "";

        const directImage = root.normalizeImageLocation(notification.image);
        if (directImage !== "")
            return directImage;

        // Several screenshot tools put the captured file in the app-icon
        // argument rather than the notification image hint. Only accept actual
        // paths/URLs here so regular symbolic application icons stay icons.
        if (root.appIconCanBePreview(notification.appIcon))
            return root.normalizeImageLocation(notification.appIcon);

        return "";
    }

    function renderBody(body) {
        let text = (body || "").trim();
        if (text === "")
            return "";

        text = text
            .replace(/&/g, "&amp;")
            .replace(/</g, "&lt;")
            .replace(/>/g, "&gt;");

        text = text.replace(/`([^`]+)`/g, "<code>$1</code>");
        text = text.replace(/\*\*([^*]+)\*\*/g, "<b>$1</b>");
        text = text.replace(/(^|[^*])\*([^*]+)\*(?!\*)/g, "$1<i>$2</i>");
        text = text.replace(/\[([^\]]+)\]\((https?:\/\/[^\s)]+)\)/g, '<a href="$2">$1</a>');

        const lines = text.split(/\n/);
        let inList = false;
        const rendered = [];

        for (const line of lines) {
            const bulletMatch = line.match(/^\s*[-*]\s+(.*)$/);
            if (bulletMatch) {
                if (!inList) {
                    rendered.push("<ul>");
                    inList = true;
                }
                rendered.push(`<li>${bulletMatch[1]}</li>`);
                continue;
            }

            if (inList) {
                rendered.push("</ul>");
                inList = false;
            }

            rendered.push(line);
        }

        if (inList)
            rendered.push("</ul>");

        return rendered.join("<br/>");
    }

    function setDoNotDisturb(value) {
        root.toastsEnabled = !value;
        root.tracer.info("dndSet", function() { return { enabled: !value } });
    }

    function toggleDoNotDisturb() {
        root.toastsEnabled = !root.toastsEnabled;
        root.tracer.info("dndToggled", function() { return { enabled: root.toastsEnabled } });
    }

    function executePayload(payload) {
        if (!payload || payload.service !== "notifications") {
            if (payload) root.tracer.warn("executePayload.wrongService", function() { return { service: payload.service } });
            return false;
        }

        root.tracer.debug("executePayload", function() { return { op: payload.op } });
        switch (payload.op) {
        case "setDnd":
            root.setDoNotDisturb(!!payload.enabled);
            return true;
        case "toggleDnd":
            root.setDoNotDisturb(!root.doNotDisturbEnabled);
            return true;
        case "clearAll":
            root.clearAll();
            return true;
        default:
            root.tracer.warn("executePayload.unknownOp", function() { return { op: payload.op } });
            return false;
        }
    }

    PersistentProperties {
        id: state
        property bool toastsEnabled: true
        reloadableId: "notificationCenterState"
    }

    NotificationServer {
        id: server
        actionsSupported: true
        actionIconsSupported: false
        bodySupported: true
        bodyHyperlinksSupported: false
        bodyMarkupSupported: false
        imageSupported: true
        bodyImagesSupported: false
        persistenceSupported: true
        keepOnReload: true

        // Preserve the review harness on stock Quickshell. The Nix package
        // provides native timing so identical replacements can restart expiry.
        Component.onCompleted: {
            if ("honorExpireTimeout" in server)
                server.honorExpireTimeout = true;
        }

        onNotification: function(notification) {
            if (notification.lastGeneration && notification.transient) {
                notification.expire();
                return;
            }
            notification.tracked = true;
        }
    }
}
