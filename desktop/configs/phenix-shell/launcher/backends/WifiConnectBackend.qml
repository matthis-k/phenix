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

    property var network: NetworkService
    property var shellScreenState: null
    property bool launcherOpen: false
    property bool allowNetworkAccess: !TestMode.isActive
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
        function onNetworksChanged() { if (root.scoped) root.queueRefresh(); }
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
            switchState: network.wifiEnabled,
            switchActions: actions,
            actionList: [actions.toggle, actions.on, actions.off]
        }, 0.98);
    }

    function actionRow(raw, id, index) {
        const score = 0.98 - index * 0.025;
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
        const found = network.wifiAvailable ? WifiQuery.results(network.networks, filter).slice(0, root.maxResults) : [];
        const children = found.map((item, index) => nodeForNetwork(item, raw, index, parsed.implicit));
        if (children.length === 0) {
            const message = !network.wifiAvailable ? qsTr("Wi-Fi is unavailable or turned off")
                : network.scanning ? qsTr("Looking for Wi-Fi networks…")
                : filter ? qsTr("No matching Wi-Fi networks") : qsTr("No Wi-Fi networks found");
            children.push(scopedNode(raw, {
                id: "wifi-connect:status",
                kind: "status",
                behavior: { selectable: false },
                label: message
            }, parsed.implicit ? 0.77 : 0.95));
        }
        return backendRootDto(children, scope);
    }

    function nodeForNetwork(item, raw, index, implicit) {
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
            actionList: actions
        }, 0.98 - index * 0.45 / root.maxResults - (implicit ? 0.18 : 0));
    }

    function activate(result, action) {
        if (!root.scoped || !root.allowNetworkAccess || !network.wifiAvailable || network.busy
                || !action || action.id !== "connect")
            return;
        const id = action.payload && action.payload.networkId;
        // Don't reconnect by a free-text SSID or act on a vanished row.
        const current = (network.networks || []).find(item => item.id === id);
        if (!current || current.connected)
            return;
        if (!network.isOpenNetwork(current)) {
            if (shellScreenState && shellScreenState.openWifiNetwork)
                shellScreenState.openWifiNetwork(current.id);
            return;
        }
        network.connectNetwork(current.id, {});
    }
}
