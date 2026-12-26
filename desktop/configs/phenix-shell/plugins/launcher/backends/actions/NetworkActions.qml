import QtQml
import qs.services
import "../../logic/EvaluationProfiles.js" as EvalProfiles
import "../../logic/WifiConnectQuery.js" as WifiQuery

QtObject {
    required property QtObject wifi
    // Actions from plugins, and the backend they build results with.
    property var extensions: []
    property var host: null

    id: root

    readonly property var tracer: Logger.scope("backend.actions.network", { category: "backend" })
    readonly property var prof: Profiler.scope("backend.actions.network", { category: "backend" })

    function roots(context) {
        tracer.trace("roots", function() { return {}; });
        return [{
            id: "network",
            display: {
                title: qsTr("Networking"),
                icon: "network-wireless-symbolic",
                iconColor: Config.styling.primaryAccent
            },
            match: {
                aliases: ["net", "network", "networking"],
                evaluationProfile: EvalProfiles.groupProfile()
            },
            replaceQuery: "networking ",
            action: { replaceQuery: "networking " },
            template: "flat-action-group",
            behavior: { filterChildren: true },
            children: [wifiNode()].concat(extensions.filter(extension => extension.networkNode)
                .map(extension => extension.networkNode(host)))
        }];
    }

    function wifiNode() {
        return {
            id: "wifi",
            display: {
                title: qsTr("Wi-Fi"),
                icon: wifi.wifiStatusIconName,
                iconColor: wifi.accent
            },
            match: { aliases: ["wifi", "wi-fi"] },
            template: "switch",
            behavior: { requireSwitchSubject: true },
            interactions: {
                settings: {
                    label: qsTr("Wi-Fi Settings"),
                    recipe: [["run-service", { service: "dashboard", tab: "wifi" }]],
                    dismiss: "dismiss"
                }
            },
            switchState: wifi.wifiEnabled,
            switchActions: {
                toggle: switchAction("toggle", qsTr("Toggle"), null,
                    { service: "network", op: "toggleWifi" },
                    WifiQuery.actionAliases("toggle"), null),
                on: switchAction("on", qsTr("Turn on"), true,
                    { service: "network", op: "setWifiEnabled", enabled: true },
                    WifiQuery.actionAliases("on"),
                    { title: qsTr("Turn Wi-Fi on"), subtitle: qsTr("Enable wireless networking"), icon: "network-wireless-symbolic" }),
                off: switchAction("off", qsTr("Turn off"), false,
                    { service: "network", op: "setWifiEnabled", enabled: false },
                    WifiQuery.actionAliases("off"),
                    { title: qsTr("Turn Wi-Fi off"), subtitle: qsTr("Disable wireless networking"), icon: "network-wireless-offline-symbolic" })
            }
        };
    }

    function switchAction(id, title, state, payload, aliases, presentation) {
        return {
            id: id,
            title: title,
            state: state,
            aliases: aliases || [],
            presentation: presentation || null,
            payload: payload || {}
        };
    }
}
