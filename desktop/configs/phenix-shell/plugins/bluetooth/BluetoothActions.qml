import QtQml
import qs.services
import "BluetoothDeviceQuery.js" as Query

// The launcher's Bluetooth results: the switch under Networking, the settings
// page and the devices of "bluetooth ...". Fills "launcher.actions", see
// DesktopActionsBackend.
QtObject {
    id: root

    // A BluetoothDomain, or a fixture with its state.
    required property var bluetooth
    property var pathPolicy: Query.defaultPathPolicy
    readonly property string service: "bluetooth"
    readonly property var deviceEntries: entries()
    signal changed()

    onDeviceEntriesChanged: changed()
    property Connections observed: Connections {
        target: root.bluetooth
        function onRevisionChanged() { root.changed(); }
    }

    function execute(payload) { return bluetooth.executePayload(payload); }

    function settingsRow(raw, request, host) {
        if (!["bluetooth settings", "bt settings"].includes(Query.normalized(raw)))
            return null;
        const action = host.actionDto("open-settings", qsTr("Open settings"), settingsPayload);
        action.default = true;
        return host.nodeDto({
            id: "desktop-actions:dashboard:settings:bluetooth",
            label: qsTr("Bluetooth Settings"),
            subtitle: qsTr("Quick Settings"),
            icon: bluetooth.glyph,
            evaluationProfile: host.profiles.leaf({ strategies: [], evidence: ["provider-discovery"] }),
            actionList: [action],
            meta: { exactNavigation: true, discovery: { request, score: 0.99 } }
        });
    }

    readonly property var settingsPayload: ({ service: "dashboard", tab: "bluetooth" })

    function actionLabel(operation) {
        return operation === "pair" ? qsTr("Pair") : qsTr("Connect");
    }

    function operationLabel(operation) {
        return operation === "pair" ? qsTr("Pair a Bluetooth device") : qsTr("Connect a Bluetooth device");
    }

    function entries() {
        if (!bluetooth.canDiscover) return [];
        const out = [];
        for (const device of bluetooth.devices || []) {
            const operation = bluetooth.launcherOperation(device);
            if (!operation) continue;
            const id = bluetooth.deviceKey(device);
            const name = bluetooth.displayName(device);
            if (!id || !name) continue;
            out.push({ id, name, search: Query.normalized(name), operation });
        }
        return out;
    }

    function resultNode(host, id, label, request, score, action, metadata, subtitle) {
        if (action) action.default = true;
        return host.nodeDto({
            id: "desktop-actions:bluetooth-picker:" + id, label,
            subtitle: subtitle || "", icon: bluetooth.glyph || "bluetooth-symbolic",
            kind: action ? "backend-result" : "status", showWhenQueryEmpty: true,
            behavior: { selectable: !!action },
            evaluationProfile: host.profiles.leaf({ strategies: [], evidence: ["provider-discovery"] }),
            actionList: action ? [action] : [],
            meta: Object.assign({ recordUsage: false, discovery: { request, score } }, metadata || {})
        });
    }

    function group(host, id, title, raw, children, action, score) {
        return host.discoveryGroupDto(raw, "desktop-actions:bluetooth-picker:" + id, title,
            children, score ?? 0.98, action, bluetooth.glyph || "bluetooth-symbolic", {
                maxChildren: children.length,
                meta: action ? { actionHint: qsTr("Open Bluetooth in Quick Settings") } : {}
            });
    }

    function deviceRow(host, hit, raw, index, requiresChoice) {
        const item = hit.item;
        const verb = actionLabel(item.operation);
        const title = requiresChoice ? item.name : item.operation === "pair"
            ? qsTr("Pair %1").arg(item.name) : qsTr("Connect to %1").arg(item.name);
        return resultNode(host, "device:" + item.operation + ":" + encodeURIComponent(item.id),
            title, raw, 0.98 - hit.penalty - 0.004 * index,
            host.actionDto(item.operation, verb, { service: "bluetooth", op: item.operation, id: item.id }),
            { explicitSelection: requiresChoice, pathPenalty: hit.penalty, showSubtitle: !requiresChoice,
                actionHint: verb }, requiresChoice ? "" : qsTr("Bluetooth"));
    }

    function scopeRoot(query, context, host) {
        if (!query) return null;
        const raw = context?.directive?.raw ?? query.raw;
        const settings = host.shellScreenState ? settingsRow(query.raw, raw, host) : null;
        if (settings)
            return host.backendRootDto([settings], { behavior: { providerDiscovery: true } });
        const intent = Query.parse(raw);
        if (!intent) return null;
        const scope = { behavior: { providerDiscovery: true } };
        if (intent.mode === "command" || intent.mode === "browse") {
            // Without the dashboard there are only the devices to choose from.
            const action = host.shellScreenState
                ? host.actionDto("open-settings", qsTr("Open Bluetooth in Quick Settings"), settingsPayload) : null;
            if (action && intent.mode === "command")
                return host.backendRootDto([resultNode(host, intent.operation, operationLabel(intent.operation), raw, 0.98, action,
                    { actionHint: qsTr("Open Bluetooth in Quick Settings") })], scope);
            if (action) action.default = true;
            const matches = Query.resolve(deviceEntries, intent, pathPolicy).hits.slice(0, host.maxResults);
            const children = matches.map((hit, index) => deviceRow(host, hit, raw, index, true));
            if (!children.length)
                children.push(resultNode(host, intent.operation + ":empty",
                    bluetooth.emptyText || qsTr("No matching Bluetooth devices"), raw, 0.9));
            return host.backendRootDto([group(host, intent.operation, operationLabel(intent.operation), raw, children, action)], scope);
        }

        const resolved = Query.resolve(deviceEntries, intent, pathPolicy);
        if (!resolved.hits.length) {
            if (!intent.operation) return null;  // A speculative device name leaves other providers alone.
            return host.backendRootDto([resultNode(host, intent.operation + ":empty",
                bluetooth.emptyText || qsTr("No matching Bluetooth devices"), raw, 0.9)], scope);
        }
        if (resolved.direct)
            return host.backendRootDto([deviceRow(host, resolved.hits[0], raw, 0, false)], scope);
        const candidates = resolved.hits.slice(0, host.maxResults);
        const groups = [];
        for (const operation of ["connect", "pair"]) {
            const siblings = candidates.filter(hit => hit.item.operation === operation);
            const children = siblings.map((hit, index) => deviceRow(host, hit, raw, index, true));
            if (children.length)
                groups.push(group(host, operation, actionLabel(operation), raw, children, null,
                    0.98 - siblings[0].penalty - (operation === "pair" ? 0.001 : 0)));
        }
        return host.backendRootDto([group(host, "devices", qsTr("Bluetooth"), raw, groups, null)], scope);
    }

    function networkNode(host) {
        return {
            id: "bluetooth",
            display: {
                title: qsTr("Bluetooth"),
                icon: bluetooth.glyph,
                iconColor: bluetooth.checked ? Config.styling.bluetooth : Config.styling.text1
            },
            match: { aliases: ["bt", "bluetooth"] },
            template: "switch",
            behavior: { requireSwitchSubject: true },
            interactions: !host.shellScreenState ? {} : {
                settings: {
                    label: qsTr("Bluetooth Settings"),
                    recipe: [["run-service", settingsPayload]],
                    dismiss: "dismiss"
                }
            },
            switchState: bluetooth.checked,
            switchActions: {
                toggle: switchAction("toggle", qsTr("Toggle"), null,
                    { service: "bluetooth", op: "toggle" },
                    ["toggle", "switch"], null),
                on: switchAction("on", qsTr("Turn on"), true,
                    { service: "bluetooth", op: "setEnabled", enabled: true },
                    ["on", "enable", "start"],
                    { title: qsTr("Turn Bluetooth on"), subtitle: qsTr("Enable Bluetooth devices"), icon: bluetooth.glyph }),
                off: switchAction("off", qsTr("Turn off"), false,
                    { service: "bluetooth", op: "setEnabled", enabled: false },
                    ["off", "disable", "stop"],
                    { title: qsTr("Turn Bluetooth off"), subtitle: qsTr("Disable Bluetooth devices"), icon: bluetooth.glyph })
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
