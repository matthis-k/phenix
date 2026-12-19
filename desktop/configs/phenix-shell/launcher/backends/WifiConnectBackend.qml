import QtQuick
import qs.services
import "../logic/EvaluationProfiles.js" as EvalProfiles
import "../logic/WifiConnectQuery.js" as WifiQuery

LauncherBackendBase {
    id: root

    backendId: "wifi-connect"
    name: qsTr("Wi-Fi")
    category: qsTr("Networking")
    helpDescription: qsTr("Find and connect to a Wi-Fi network")
    helpIcon: "network-wireless-symbolic"
    helpPrefixes: ["wifi connect"]
    priority: 125
    maxResults: 12
    routes: [
        { pattern: WifiQuery.connectRoutePattern, priority: root.priority + 1, combine: "exclusive", afterEmpty: "stop" },
        { pattern: WifiQuery.routePattern, priority: root.priority, combine: "exclusive", afterEmpty: "stop" }
    ]

    required property QtObject network
    property var shellScreenState: null
    property bool launcherOpen: false
    property bool allowNetworkAccess: !TestMode.isActive
    property var pathPolicy: WifiQuery.defaultPathPolicy
    readonly property var intent: controller ? WifiQuery.parse(controller.query) : null
    readonly property bool wifiViewOpen: launcherOpen && !!controller
        && (controller.backends || []).indexOf(root) >= 0 && intent !== null
    readonly property bool scoped: wifiViewOpen && intent.kind === "networks"
    readonly property int refreshInterval: 10000
    property double lastScanAt: -1

    property Timer scanTimer: Timer {
        interval: root.refreshInterval
        running: root.scoped && root.allowNetworkAccess
        repeat: true
        triggeredOnStart: true
        onTriggered: root.scanIfDue(Date.now())
    }

    // Re-evaluate only the current scope; service updates never restart a
    // radio scan or publish old query results.
    property Timer refreshTimer: Timer {
        interval: 35
        repeat: false
        onTriggered: {
            if (root.wifiViewOpen)
                root.controller.searchRequested(root.controller.query, root.controller.generation);
        }
    }

    property Connections wifiUpdates: Connections {
        target: root.network
        function onNetworksChanged() { root.queueRefresh(); }
        function onScanningChanged() { if (root.scoped) root.queueRefresh(); }
        function onWifiEnabledChanged() { root.queueRefresh(); }
        function onWifiAvailableChanged() {
            root.queueRefresh();
            if (root.network.wifiAvailable)
                root.scanIfDue(Date.now());
        }
    }

    function queueRefresh() {
        if (root.wifiViewOpen && !refreshTimer.running)
            refreshTimer.start();
    }

    function scanIfDue(now) {
        if (!root.scoped || !root.allowNetworkAccess || !network.wifiAvailable || network.busy
                || (lastScanAt >= 0 && now - lastScanAt < refreshInterval))
            return false;
        lastScanAt = now;
        network.rescan();
        return true;
    }

    function shouldParticipate(rawQuery, directive, query) {
        return WifiQuery.parse(rawQuery) !== null;
    }

    function scopedNode(raw, options, score) {
        return root.nodeDto(Object.assign({
            showWhenQueryEmpty: true,
            evaluationProfile: EvalProfiles.leafProfile({ strategies: [], evidence: ["provider-discovery"] })
        }, options, {
            meta: Object.assign({ recordUsage: false, discovery: { request: raw, score: score } }, options.meta || {})
        }));
    }

    function radioAction(id) {
        const payload = id === "toggle" ? { service: "network", op: "toggleWifi" }
            : { service: "network", op: "setWifiEnabled", enabled: id === "on" };
        const label = id === "toggle" ? qsTr("Toggle Wi-Fi") : id === "on" ? qsTr("Turn Wi-Fi on") : qsTr("Turn Wi-Fi off");
        const action = root.actionDto(id, label, payload);
        action.default = true;
        return action;
    }

    function radioToggle(raw) {
        const actions = {
            toggle: radioAction("toggle"),
            on: radioAction("on"),
            off: radioAction("off")
        };
        return scopedNode(raw, {
            id: "wifi-connect:radio",
            kind: "switch",
            label: qsTr("Wi-Fi"),
            subtitle: network.wifiEnabled ? qsTr("On") : qsTr("Off"),
            icon: network.wifiStatusIconName || root.helpIcon,
            iconColor: network.accent,
            interactions: {
                settings: {
                    label: qsTr("Wi-Fi Settings"),
                    recipe: [["run-service", { service: "dashboard", tab: "wifi" }]],
                    dismiss: "dismiss"
                }
            },
            switchState: network.wifiEnabled,
            switchActions: actions,
            actionList: [actions.toggle, actions.on, actions.off]
        }, 0.98);
    }

    function openWifiSettingsAction() {
        const action = root.actionDto("open-wifi-settings", qsTr("Open Wi-Fi in Quick Settings"),
            { service: "dashboard", tab: "wifi" });
        action.default = true;
        return action;
    }

    function actionRow(raw, id, index) {
        const score = 0.98 - index * 0.025;
        if (id === "settings") {
            return scopedNode(raw, {
                id: "wifi-connect:settings",
                label: qsTr("Wi-Fi Settings"),
                subtitle: qsTr("Quick Settings"),
                actionList: [openWifiSettingsAction()]
            }, score);
        }
        if (id !== "connect") {
            const action = radioAction(id);
            return scopedNode(raw, {
                id: "wifi-connect:action:" + id,
                label: action.label,
                actionList: [action]
            }, score);
        }
        const command = "wifi connect ";
        const action = root.actionDto("open-picker", qsTr("Choose network"), { replaceQuery: command });
        action.default = true;
        return scopedNode(raw, {
            id: "wifi-connect:open-picker",
            label: qsTr("Connect to Wi-Fi"),
            subtitle: qsTr("Find a nearby network"),
            meta: { replaceQuery: command },
            actionList: [action]
        }, score);
    }

    function rootNode(query, context) {
        const raw = context && context.directive ? context.directive.raw : query && query.raw || "";
        const parsed = WifiQuery.parse(raw);
        if (!parsed)
            return null;
        const scope = { behavior: { providerDiscovery: true } };
        if (parsed.kind === "toggle")
            return backendRootDto([radioToggle(raw)], scope);
        if (parsed.kind === "actions")
            return backendRootDto(parsed.ids.map((id, index) => actionRow(raw, id, index)), scope);

        const filter = parsed.filter;
        const resolved = WifiQuery.resolveNetworkResults(network.wifiAvailable ? network.networks : [], parsed, root.pathPolicy);
        const children = resolved.matches.slice(0, root.maxResults)
            .map((match, index) => nodeForNetwork(match, raw, index));
        if (children.length === 0) {
            const message = !network.wifiAvailable ? qsTr("Wi-Fi is unavailable or turned off")
                : network.scanning ? qsTr("Looking for Wi-Fi networks…")
                : filter ? qsTr("No matching Wi-Fi networks") : qsTr("No Wi-Fi networks found");
            children.push(scopedNode(raw, {
                id: "wifi-connect:status",
                kind: "status",
                behavior: { selectable: false },
                label: message
            }, 0.95 - resolved.penalty));
        }
        const open = openWifiSettingsAction();
        const group = discoveryGroupDto(raw, "wifi-connect:networks", qsTr("Connect to Wi-Fi"),
            children, 0.98 - resolved.penalty, open, root.helpIcon, {
                meta: { explicitSelection: true, actionHint: qsTr("Open Wi-Fi in Quick Settings") }
            });
        return backendRootDto([group], scope);
    }

    function nodeForNetwork(match, raw, index) {
        const item = match.item;
        const secure = !network.isOpenNetwork(item);
        const actions = item.connected ? [] : [root.actionDto("connect",
            secure ? qsTr("Open network setup") : qsTr("Connect"), { networkId: item.id })];
        if (actions.length)
            actions[0].default = true;
        return scopedNode(raw, {
            id: "wifi-connect:" + WifiQuery.key(item),
            kind: item.connected ? "status" : "backend-result",
            behavior: { selectable: !item.connected },
            label: item.ssid,
            subtitle: item.connected ? qsTr("Connected") : network.securityLabel(item),
            icon: network.wifiIconName(item),
            iconColor: item.connected ? network.accent : Config.styling.text1,
            meta: Object.assign({ explicitSelection: true, queryPath: match.path, pathPenalty: match.penalty }, item.connected ? { statusHint: qsTr("Connected") }
                : secure ? { actionHint: qsTr("Connect…") } : {}),
            actionList: actions
        }, 0.98 - index * 0.45 / root.maxResults - match.penalty);
    }

    function activate(result, action) {
        if (!root.scoped || !root.allowNetworkAccess || !network.wifiAvailable || network.busy
                || !action || action.id !== "connect")
            return false;
        const id = action.payload && action.payload.networkId;
        // Don't reconnect by a free-text SSID or act on a vanished row.
        const current = (network.networks || []).find(item => item.id === id);
        if (!current || current.connected)
            return false;
        if (!network.isOpenNetwork(current)) {
            if (!shellScreenState?.openWifiNetwork)
                return false;
            shellScreenState.openWifiNetwork(current.id);
            return true;
        }
        // Accepted for dispatch, not a claim that association succeeded.
        return network.connectNetwork(current.id, {}) !== false;
    }
}
