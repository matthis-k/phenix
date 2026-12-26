import QtQml
import qs.services

// The launcher's notification results: Do Not Disturb, clearing and the
// notifications page. Fills "launcher.actions", see DesktopActionsBackend.
QtObject {
    id: root

    // A NotificationsDomain, or a fixture with its state.
    required property var notifications
    readonly property string service: "notifications"
    signal changed()
    property Connections observed: Connections {
        target: root.notifications
        function onCheckedChanged() { root.changed(); }
        function onHasCriticalChanged() { root.changed(); }
    }

    function execute(payload) { return notifications.executePayload(payload); }

    function scopeRoot(query, context, host) {
        return host.queryText(query) !== "notifications" ? null : host.intentRoot([host.pageIntent("notifications",
            qsTr("Notifications"), "notifications-symbolic", "warning")], query, context);
    }

    function roots(host) {
        return [{
            id: "notifications",
            display: {
                title: qsTr("Notifications"),
                icon: "notifications-symbolic",
                iconColor: Config.styling.warning
            },
            match: {
                aliases: ["notif", "notifications", "notification"],
                evaluationProfile: host.profiles.group()
            },
            template: "flat-action-group",
            behavior: { filterChildren: true },
            children: [
                {
                    id: "dnd",
                    display: {
                        title: qsTr("Do Not Disturb"),
                        icon: "notifications-disabled-symbolic",
                        iconColor: notifications.checked ? Config.styling.warning : Config.styling.text1
                    },
                    match: { aliases: ["dnd", "do not disturb"] },
                    template: "switch",
                    interactions: host.pageInteractions(qsTr("Notification Settings"), { service: "dashboard", tab: "notifications" }),
                    switchState: notifications.checked,
                    switchActions: {
                        toggle: {
                            id: "toggle",
                            title: qsTr("Toggle"),
                            state: null,
                            aliases: ["toggle", "switch"],
                            payload: { service: "notifications", op: "toggleDnd" }
                        },
                        on: {
                            id: "on",
                            title: qsTr("Enable"),
                            state: true,
                            aliases: ["on", "enable", "silence"],
                            presentation: {
                                title: qsTr("Enable Do Not Disturb"),
                                subtitle: qsTr("Silence non-critical notifications"),
                                icon: "notifications-disabled-symbolic"
                            },
                            payload: { service: "notifications", op: "setDnd", enabled: true }
                        },
                        off: {
                            id: "off",
                            title: qsTr("Disable"),
                            state: false,
                            aliases: ["off", "disable", "resume"],
                            presentation: {
                                title: qsTr("Disable Do Not Disturb"),
                                subtitle: qsTr("Resume normal notifications"),
                                icon: "notifications-symbolic"
                            },
                            payload: { service: "notifications", op: "setDnd", enabled: false }
                        }
                    }
                },
                {
                    id: "clear",
                    display: {
                        title: qsTr("Clear All"),
                        subtitle: qsTr("Dismiss all current notifications"),
                        icon: "user-trash-symbolic",
                        iconColor: Config.styling.critical
                    },
                    match: { aliases: ["clear", "clear-all"] },
                    behavior: { requiredSearchContext: ["notification", "notifications", "notif"] },
                    action: { service: "notifications", op: "clearAll" }
                }
            ]
        }];
    }
}
