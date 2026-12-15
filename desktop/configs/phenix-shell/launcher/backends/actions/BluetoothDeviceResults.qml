import QtQml
import qs.services
import "../../logic/BluetoothDeviceQuery.js" as Query
import "../../logic/EvaluationProfiles.js" as EvalProfiles

QtObject {
    id: provider
    required property QtObject host
    required property QtObject bluetooth
    property var pathPolicy: Query.defaultPathPolicy
    readonly property var deviceEntries: entries()
    onDeviceEntriesChanged: Qt.callLater(host.refreshBluetoothResults)

    function isDeviceQuery(raw) {
        const parsed = Query.parse(raw);
        return parsed !== null && parsed.mode !== "command";
    }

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

    function resultNode(id, label, request, score, action, metadata, subtitle) {
        if (action) action.default = true;
        return host.nodeDto({
            id: "desktop-actions:bluetooth-picker:" + id, label,
            subtitle: subtitle || "", icon: bluetooth.glyph || "bluetooth-symbolic",
            kind: action ? "backend-result" : "status", showWhenQueryEmpty: true,
            behavior: { selectable: !!action },
            evaluationProfile: EvalProfiles.leafProfile({ strategies: [], evidence: ["provider-discovery"] }),
            actionList: action ? [action] : [],
            meta: Object.assign({ recordUsage: false, discovery: { request, score } }, metadata || {})
        });
    }

    function group(id, title, raw, children, action, score) {
        return host.discoveryGroupDto(raw, "desktop-actions:bluetooth-picker:" + id, title,
            children, score ?? 0.98, action, bluetooth.glyph || "bluetooth-symbolic", {
                maxChildren: children.length,
                meta: action ? { actionHint: qsTr("Open Bluetooth in Quick Settings") } : {}
            });
    }

    function deviceRow(hit, raw, index, requiresChoice) {
        const item = hit.item;
        const verb = actionLabel(item.operation);
        const title = requiresChoice ? item.name : item.operation === "pair"
            ? qsTr("Pair %1").arg(item.name) : qsTr("Connect to %1").arg(item.name);
        return resultNode("device:" + item.operation + ":" + encodeURIComponent(item.id),
            title, raw, 0.98 - hit.penalty - 0.004 * index,
            host.actionDto(item.operation, verb, { service: "bluetooth", op: item.operation, id: item.id }),
            { explicitSelection: requiresChoice, pathPenalty: hit.penalty, showSubtitle: !requiresChoice,
                actionHint: verb }, requiresChoice ? "" : qsTr("Bluetooth"));
    }

    function rootNode(query, context) {
        const raw = context?.directive?.raw ?? query.raw;
        const intent = Query.parse(raw);
        if (!intent) return null;
        const scope = { behavior: { providerDiscovery: true } };
        if (intent.mode === "command" || intent.mode === "browse") {
            const action = host.actionDto("open-settings", qsTr("Open Bluetooth in Quick Settings"), { service: "dashboard", tab: "bluetooth" });
            if (intent.mode === "command")
                return host.backendRootDto([resultNode(intent.operation, operationLabel(intent.operation), raw, 0.98, action,
                    { actionHint: qsTr("Open Bluetooth in Quick Settings") })], scope);
            action.default = true;
            const matches = Query.resolve(deviceEntries, intent, pathPolicy).hits.slice(0, host.maxResults);
            const children = matches.map((hit, index) => deviceRow(hit, raw, index, true));
            if (!children.length)
                children.push(resultNode(intent.operation + ":empty",
                    bluetooth.emptyText || qsTr("No matching Bluetooth devices"), raw, 0.9));
            return host.backendRootDto([group(intent.operation, operationLabel(intent.operation), raw, children, action)], scope);
        }

        const resolved = Query.resolve(deviceEntries, intent, pathPolicy);
        if (!resolved.hits.length) {
            if (!intent.operation) return null;  // A speculative device name leaves other providers alone.
            return host.backendRootDto([resultNode(intent.operation + ":empty",
                bluetooth.emptyText || qsTr("No matching Bluetooth devices"), raw, 0.9)], scope);
        }
        if (resolved.direct)
            return host.backendRootDto([deviceRow(resolved.hits[0], raw, 0, false)], scope);
        const candidates = resolved.hits.slice(0, host.maxResults);
        const groups = [];
        for (const operation of ["connect", "pair"]) {
            const siblings = candidates.filter(hit => hit.item.operation === operation);
            const children = siblings.map((hit, index) => deviceRow(hit, raw, index, true));
            if (children.length)
                groups.push(group(operation, actionLabel(operation), raw, children, null,
                    0.98 - siblings[0].penalty - (operation === "pair" ? 0.001 : 0)));
        }
        return host.backendRootDto([group("devices", qsTr("Bluetooth"), raw, groups, null)], scope);
    }
}
