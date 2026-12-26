import QtQml
import qs.services
import "WifiConnectQuery.js" as WifiQuery

// The launcher's network results: the Networking group and the actions and
// networks of "wifi ...". Fills "launcher.actions", see DesktopActionsBackend.
QtObject {
    id: root

    // A NetworkDomain, or a fixture with its state.
    required property var network
    readonly property var wifi: network.wifi
    property bool allowScans: !TestMode.isActive
    property var pathPolicy: WifiQuery.defaultPathPolicy
    readonly property string service: "network"
    readonly property var route: [
        { pattern: WifiQuery.connectRoutePattern, priority: 126, combine: "exclusive", afterEmpty: "stop" },
        { pattern: WifiQuery.routePattern, priority: 125, combine: "exclusive", afterEmpty: "stop" }
    ]
    readonly property var help: ({
        backendId: "wifi-connect", enabled: true, helpTitle: qsTr("Wi-Fi"),
        helpDescription: qsTr("Find and connect to a Wi-Fi network"),
        helpIcon: root.icon, helpPrefixes: ["wifi connect"]
    })
    readonly property string icon: "network-wireless-symbolic"
    readonly property int maxNetworks: 12
    signal changed()

    // What the last query asked for: the `kind` of WifiConnectQuery.parse(), or "".
    property string viewed: ""
    readonly property int scanInterval: 10000
    property double lastScanAt: -1

    // Asks for the results again. If the launcher still shows networks, that
    // calls watchNetworks(), and otherwise the scans end.
    property Timer scanTimer: Timer {
        interval: root.scanInterval
        onTriggered: root.changed()
    }

    property Connections observedWifi: Connections {
        target: root.wifi
        function onWifiEnabledChanged() { root.changed(); }
        function onWifiAvailableChanged() { root.changed(); }
        function onWifiHardwareEnabledChanged() { root.changed(); }
        function onConnectedSsidChanged() { root.changed(); }
        function onNetworksChanged() { if (root.viewed) root.changed(); }
        function onScanningChanged() { if (root.viewed === "networks") root.changed(); }
    }
    property Connections observedWired: Connections {
        target: root.network.wired
        function onConnectedChanged() { root.changed(); }
    }

    function watchNetworks() {
        if (!allowScans)
            return;
        if (!scanTimer.running)
            scanTimer.start();
        Qt.callLater(() => scanIfDue(Date.now()));
    }

    function scanIfDue(now) {
        if (viewed !== "networks" || !allowScans || !wifi.wifiAvailable || wifi.busy
                || (lastScanAt >= 0 && now - lastScanAt < scanInterval))
            return false;
        lastScanAt = now;
        wifi.rescan();
        return true;
    }

    function execute(payload) {
        return payload.op === "join" ? join(payload.networkId) : network.executePayload(payload);
    }

    function join(id) {
        if (!wifi.wifiAvailable || wifi.busy)
            return false;
        // Don't reconnect by a free-text SSID or act on a vanished row.
        const current = (wifi.networks || []).find(item => item.id === id);
        if (!current || current.connected || !wifi.isOpenNetwork(current))
            return false;
        // Accepted for dispatch, not a claim that association succeeded.
        return wifi.connectNetwork(current.id, {}) !== false;
    }

    function roots(host) {
        return [{
            id: "network",
            display: {
                title: qsTr("Networking"),
                icon: root.icon,
                iconColor: Config.styling.primaryAccent
            },
            match: {
                aliases: ["net", "network", "networking"],
                evaluationProfile: host.profiles.group()
            },
            replaceQuery: "networking ",
            action: { replaceQuery: "networking " },
            template: "flat-action-group",
            behavior: { filterChildren: true },
            children: [wifiNode(host)].concat(host.extensions.filter(extension => extension.networkNode)
                .map(extension => extension.networkNode(host)))
        }];
    }

    function wifiNode(host) {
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
            interactions: host.pageInteractions(qsTr("Wi-Fi Settings"), { service: "dashboard", tab: "wifi" }),
            switchState: wifi.wifiEnabled,
            switchActions: {
                toggle: switchAction("toggle", qsTr("Toggle"), null, null),
                on: switchAction("on", qsTr("Turn on"), true,
                    { title: qsTr("Turn Wi-Fi on"), subtitle: qsTr("Enable wireless networking"), icon: "network-wireless-symbolic" }),
                off: switchAction("off", qsTr("Turn off"), false,
                    { title: qsTr("Turn Wi-Fi off"), subtitle: qsTr("Disable wireless networking"), icon: "network-wireless-offline-symbolic" })
            }
        };
    }

    function radioPayload(id) {
        return id === "toggle" ? { service: "network", op: "toggleWifi" }
            : { service: "network", op: "setWifiEnabled", enabled: id === "on" };
    }

    function switchAction(id, title, state, presentation) {
        return { id, title, state, presentation, aliases: WifiQuery.actionAliases(id), payload: radioPayload(id) };
    }

    function defaultAction(host, id, label, payload) {
        const action = host.actionDto(id, label, payload);
        action.default = true;
        return action;
    }

    function scopedNode(host, raw, options, score) {
        return host.nodeDto(Object.assign({
            icon: root.icon,
            showWhenQueryEmpty: true,
            evaluationProfile: host.profiles.leaf({ strategies: [], evidence: ["provider-discovery"] })
        }, options, {
            meta: Object.assign({ recordUsage: false, discovery: { request: raw, score: score } }, options.meta || {})
        }));
    }

    function radioAction(host, id) {
        const label = id === "toggle" ? qsTr("Toggle Wi-Fi") : id === "on" ? qsTr("Turn Wi-Fi on") : qsTr("Turn Wi-Fi off");
        return defaultAction(host, id, label, radioPayload(id));
    }

    function radioToggle(host, raw) {
        const actions = {
            toggle: radioAction(host, "toggle"),
            on: radioAction(host, "on"),
            off: radioAction(host, "off")
        };
        return scopedNode(host, raw, {
            id: "wifi-connect:radio",
            kind: "switch",
            label: qsTr("Wi-Fi"),
            subtitle: wifi.wifiEnabled ? qsTr("On") : qsTr("Off"),
            icon: wifi.wifiStatusIconName || root.icon,
            iconColor: wifi.accent,
            interactions: host.pageInteractions(qsTr("Wi-Fi Settings"), { service: "dashboard", tab: "wifi" }),
            switchState: wifi.wifiEnabled,
            switchActions: actions,
            actionList: [actions.toggle, actions.on, actions.off]
        }, 0.98);
    }

    // Opens the network page, if there is a dashboard.
    function settingsAction(host) {
        return host.hasPage("wifi") ? defaultAction(host, "open-wifi-settings", qsTr("Open Wi-Fi in Quick Settings"),
            { service: "dashboard", tab: "wifi" }) : null;
    }

    function actionRow(host, raw, id, index) {
        const score = 0.98 - index * 0.025;
        if (id === "settings") {
            return scopedNode(host, raw, {
                id: "wifi-connect:settings",
                label: qsTr("Wi-Fi Settings"),
                subtitle: qsTr("Quick Settings"),
                actionList: [settingsAction(host)]
            }, score);
        }
        if (id !== "connect") {
            const action = radioAction(host, id);
            return scopedNode(host, raw, {
                id: "wifi-connect:action:" + id,
                label: action.label,
                actionList: [action]
            }, score);
        }
        const command = "wifi connect ";
        return scopedNode(host, raw, {
            id: "wifi-connect:open-picker",
            label: qsTr("Connect to Wi-Fi"),
            subtitle: qsTr("Find a nearby network"),
            meta: { replaceQuery: command },
            actionList: [defaultAction(host, "open-picker", qsTr("Choose network"), { replaceQuery: command })]
        }, score);
    }

    function scopeRoot(query, context, host) {
        const raw = context?.directive ? context.directive.raw : query?.raw || "";
        const parsed = WifiQuery.parse(raw);
        viewed = parsed?.kind ?? "";
        if (!parsed)
            return null;
        const scope = { behavior: { providerDiscovery: true } };
        if (parsed.kind === "toggle")
            return host.backendRootDto([radioToggle(host, raw)], scope);
        if (parsed.kind === "actions")
            return host.backendRootDto(parsed.ids.filter(id => id !== "settings" || host.hasPage("wifi"))
                .map((id, index) => actionRow(host, raw, id, index)), scope);

        watchNetworks();
        const filter = parsed.filter;
        const resolved = WifiQuery.resolveNetworkResults(wifi.wifiAvailable ? wifi.networks : [], parsed, root.pathPolicy);
        const children = resolved.matches.slice(0, root.maxNetworks)
            .map((match, index) => nodeForNetwork(host, match, raw, index));
        if (children.length === 0) {
            const message = !wifi.wifiAvailable ? qsTr("Wi-Fi is unavailable or turned off")
                : wifi.scanning ? qsTr("Looking for Wi-Fi networks…")
                : filter ? qsTr("No matching Wi-Fi networks") : qsTr("No Wi-Fi networks found");
            children.push(scopedNode(host, raw, {
                id: "wifi-connect:status",
                kind: "status",
                behavior: { selectable: false },
                label: message
            }, 0.95 - resolved.penalty));
        }
        const open = settingsAction(host);
        const group = host.discoveryGroupDto(raw, "wifi-connect:networks", qsTr("Connect to Wi-Fi"),
            children, 0.98 - resolved.penalty, open, root.icon, {
                maxChildren: root.maxNetworks,
                meta: { explicitSelection: true, actionHint: open ? qsTr("Open Wi-Fi in Quick Settings") : "" }
            });
        return host.backendRootDto([group], scope);
    }

    // An open network is joined here. The network page asks for a password.
    function nodeForNetwork(host, match, raw, index) {
        const item = match.item;
        const secure = !wifi.isOpenNetwork(item);
        const action = item.connected ? null
            : !secure ? defaultAction(host, "connect", qsTr("Connect"), { service: "network", op: "join", networkId: item.id })
            : host.hasPage("wifi") ? defaultAction(host, "connect", qsTr("Open network setup"),
                { service: "dashboard", tab: "wifi", network: item.id })
            : null;
        const hint = item.connected ? { statusHint: qsTr("Connected") }
            : !action ? { statusHint: qsTr("Needs a password") }
            : secure ? { actionHint: qsTr("Connect…") } : {};
        return scopedNode(host, raw, {
            id: "wifi-connect:" + WifiQuery.key(item),
            kind: action ? "backend-result" : "status",
            behavior: { selectable: !!action },
            label: item.ssid,
            subtitle: item.connected ? qsTr("Connected") : wifi.securityLabel(item),
            icon: wifi.wifiIconName(item),
            iconColor: item.connected ? wifi.accent : Config.styling.text1,
            meta: Object.assign({ explicitSelection: true, queryPath: match.path, pathPenalty: match.penalty }, hint),
            actionList: action ? [action] : []
        }, 0.98 - index * 0.45 / root.maxNetworks - match.penalty);
    }
}
