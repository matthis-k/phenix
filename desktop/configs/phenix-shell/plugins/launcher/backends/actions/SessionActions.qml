import QtQml
import qs.services
import "../../logic/EvaluationProfiles.js" as EvalProfiles

QtObject {
    readonly property var tracer: Logger.scope("backend.actions.session", { category: "backend" })
    readonly property var prof: Profiler.scope("backend.actions.session", { category: "backend" })

    function node(id, aliases, title, subtitle, icon, color, operation, risk) {
        return {
            id: id,
            display: {
                title: title,
                subtitle: subtitle,
                icon: icon,
                iconColor: color
            },
            match: { aliases: aliases },
            action: { service: "session", op: operation },
            behavior: { requireExactSearchPhrase: !!risk },
            dangerous: !!risk,
            risk: risk || null
        };
    }

    function roots(context) {
        tracer.trace("roots", function() { return {}; });
        return [{
            id: "session",
            display: {
                title: qsTr("Session"),
                icon: "system-shutdown-symbolic"
            },
            match: {
                aliases: ["session", "system"],
                evaluationProfile: EvalProfiles.groupProfile({ evidence: ["field-match", "semantic"] })
            },
            template: "flat-action-group",
            behavior: { filterChildren: true },
            children: [
                node("lock", ["lock"], qsTr("Lock"), qsTr("Lock the current session"), "system-lock-screen-symbolic", Config.styling.info, "lock"),
                node("logout", ["logout", "exit"], qsTr("Log Out"), qsTr("Exit the current session"), "system-log-out-symbolic", Config.styling.warning, "logout", { level: "session", activation: "confirm-and-explicit-prefix" }),
                node("shutdown", ["shutdown", "poweroff", "power-off"], qsTr("Shut Down"), qsTr("Power off this machine"), "system-shutdown-symbolic", Config.styling.critical, "shutdown", { level: "power", activation: "confirm-and-explicit-prefix" }),
                node("reboot", ["reboot", "restart"], qsTr("Reboot"), qsTr("Restart this machine"), "system-reboot-symbolic", Config.styling.urgent, "reboot", { level: "power", activation: "confirm-and-explicit-prefix" }),
                node("hibernate", ["hibernate", "suspend-to-disk"], qsTr("Hibernate"), qsTr("Suspend this machine to disk"), "system-suspend-hibernate-symbolic", Config.styling.secondaryAccent, "hibernate", { level: "power", activation: "confirm-and-explicit-prefix" })
            ]
        }];
    }
}
