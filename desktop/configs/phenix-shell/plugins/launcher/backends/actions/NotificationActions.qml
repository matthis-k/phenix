import QtQml
import qs.services
import "../../logic/EvaluationProfiles.js" as EvalProfiles
import "../../../../services/domains" as Model

QtObject {
    required property Model.NotificationsDomain notifications

    readonly property var tracer: Logger.scope("backend.actions.notifications", { category: "backend" })
    readonly property var prof: Profiler.scope("backend.actions.notifications", { category: "backend" })

    function roots(context) {
        tracer.trace("roots", function() { return {}; });
        return [{
            id: "notifications",
            display: {
                title: qsTr("Notifications"),
                icon: "notifications-symbolic",
                iconColor: Config.styling.warning
            },
            match: {
                aliases: ["notif", "notifications", "notification"],
                evaluationProfile: EvalProfiles.groupProfile()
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
                    interactions: {
                        settings: {
                            label: qsTr("Notification Settings"),
                            recipe: [["run-service", { service: "dashboard", tab: "notifications" }]],
                            dismiss: "dismiss"
                        }
                    },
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
