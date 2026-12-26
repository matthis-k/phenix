import QtQml
import Quickshell
import qs.services
import "actions" as Actions
import "../providers" as Providers
import "../logic/SystemActionCommands.js" as SystemCommands
import "../../../services/domains" as Model
import "../logic/EvaluationProfiles.js" as EvalProfiles
import "../logic/VpnConnectQuery.js" as VpnQuery

TreeBackendBase {
    id: root
    required property Model.FeatureSet features
    required property Model.DashboardNavigation dashboardNavigation

    // Injected by the visible launcher to acquire an activation token.
    property var launchApplication: (command, desktopId) => Quickshell.execDetached({ command: command })

    readonly property var tracer: Logger.scope("backend.desktopActions", { category: "backend" })
    readonly property var prof: Profiler.scope("backend.desktopActions", { category: "backend" })

    property var shellScreenState: null
    property var vpnPathPolicy: VpnQuery.defaultPathPolicy
    category: qsTr("Desktop Actions")
    backendId: "desktop-actions"
    name: qsTr("Desktop Actions")
    helpDescription: qsTr("Run networking, session, system, and dashboard actions")
    helpIcon: "system-run"
    helpPrefixes: [":"]
    priority: 120
    maxResults: 8
    dynamicCompositeRoot: false
    scopedRootProvider: scopeRoot
    routes: [
        { pattern: "^[vV][pP][nN](?:$|\\s.*)", priority: 121, combine: "exclusive", afterEmpty: "stop" },
        { prefix: ":", priority: 120, combine: "exclusive", afterEmpty: "fallthrough" },
        { priority: 0, combine: "shared", afterEmpty: "stop" }
    ]

    property QtObject phenixActions: Actions.PhenixActions {}
    property QtObject sessionActions: Actions.SessionActions {}
    property Providers.SystemActionsProvider systemActions: Providers.SystemActionsProvider {
        availableTabs: root.dashboardNavigation.tabOrder
        brightnessAvailable: root.features.energy.brightness.available
        audioApplications: root.features.audio.revision >= 0
            ? root.features.audio.applicationStreamGroups?.() ?? [] : []
    }
    property QtObject screenshotActions: Actions.ScreenshotActions { choices: root.systemActions.screenshotChoices }
    property QtObject dashboardActions: Actions.DashboardActions { navigation: root.dashboardNavigation }
    property QtObject networkActions: Actions.NetworkActions { wifi: root.features.network.wifi; vpn: root.features.network.vpn; bluetooth: root.features.bluetooth }
    property QtObject bluetoothDevices: Actions.BluetoothDeviceResults { host: root; bluetooth: root.features.bluetooth }
    property QtObject audioActions: Actions.AudioActions { audio: root.features.audio; energy: root.features.energy }
    property QtObject powerActions: Actions.PowerActions { energy: root.features.energy }
    property QtObject notificationActions: Actions.NotificationActions { notifications: root.features.notifications }

    property Timer refreshTimer: Timer {
        interval: 40
        repeat: false
        onTriggered: {
            if (!root.controller || !root.controller.acceptsActions || !root.controller.query)
                return;
            if ((root.controller.backends || []).indexOf(root) < 0)
                return;
            root.controller.searchRequested(root.controller.query, root.controller.generation);
        }
    }

    function refreshActive() {
        root.invalidateCompositeRootCache();
        if (root.controller && root.controller.acceptsActions && root.controller.query
                && (root.controller.backends || []).indexOf(root) >= 0)
            root.refreshTimer.restart();
    }

    Connections { target: root.features.audio; function onRevisionChanged() { root.refreshActive(); } }
    Connections { target: root.features.network.vpn; ignoreUnknownSignals: true; function onRequestedChanged() { root.refreshActive(); } function onConnectedChanged() { root.refreshActive(); } function onConnectingChanged() { root.refreshActive(); } }
    Connections { target: root.features.bluetooth; function onRevisionChanged() { root.refreshActive(); } }

    function refreshBluetoothResults() {
        const session = root.controller;
        if (!session?.acceptsActions || !(session.backends || []).includes(root)
                || !bluetoothDevices.isDeviceQuery(session.query))
            return;
        root.refreshActive();
    }
    Connections { target: root.features.energy; function onProfileChanged() { root.refreshActive(); } function onGlyphChanged() { root.refreshActive(); } }
    Connections { target: root.features.stats; function onGlyphChanged() { root.refreshActive(); } }
    Connections { target: root.features.notifications; function onCheckedChanged() { root.refreshActive(); } function onHasCriticalChanged() { root.refreshActive(); } }
    Connections { target: root.features.network.wifi; function onCheckedChanged() { root.refreshActive(); } function onWifiHardwareEnabledChanged() { root.refreshActive(); } function onConnectedSsidChanged() { root.refreshActive(); } function onConnectedNetworkChanged() { root.refreshActive(); } }

    Connections { target: root.features.network.wired; function onConnectedChanged() { root.refreshActive(); } }

    function scopeRoot(query, context) {
        const vpn = vpnScopeRoot(query, context);
        if (vpn) return vpn;
        const candidates = query && systemActions.interpret({
            text: query.raw, browse: query.lastTokenEmpty,
            tokens: (query.tokens || []).map(token => token.normalized)
        });
        if (candidates) {
            const request = context?.directive?.raw ?? query.raw;
            return root.backendRootDto(candidates.map(candidate => legacySystemCandidate(candidate, request)),
                { behavior: { providerDiscovery: true } });
        }
        const setting = root.shellScreenState ? dashboardActions.directSettingsMatch(query?.raw) : null;
        if (!setting) return bluetoothDevices.rootNode(query, context);
        const action = root.actionDto("open-settings", qsTr("Open settings"), setting.payload);
        action.default = true;
        const raw = context?.directive?.raw ?? query.raw;
        return root.backendRootDto([root.nodeDto({
            id: "desktop-actions:dashboard:settings:" + setting.tab,
            label: setting.label,
            subtitle: qsTr("Quick Settings"),
            icon: setting.icon,
            evaluationProfile: EvalProfiles.leafProfile({ strategies: [], evidence: ["provider-discovery"] }),
            actionList: [action],
            meta: { exactNavigation: true, discovery: { request: raw, score: 0.99 } }
        })], { behavior: { providerDiscovery: true } });
    }

    function legacySystemCandidate(candidate, request, explicitSelection = false, score = 0.99) {
        const id = "desktop-actions:" + candidate.id.replace(/\./g, ":");
        const meta = { explicitSelection: explicitSelection || candidate.explicitSelection === true,
            exactNavigation: candidate.navigation === true, exactSystemIntent: candidate.exactSystemIntent === true,
            showSubtitle: !!candidate.subtitle, discovery: { request, score } };
        if (candidate.kind === "heading") {
            const children = candidate.children.map((child, index) =>
                legacySystemCandidate(child, request, true, 0.96 - 0.04 * index));
            const group = root.discoveryGroupDto(request, id, candidate.title, children, score, null, candidate.icon, {
                maxChildren: children.length, meta
            });
            group.iconColor = candidate.accent ? Config.styling[candidate.accent] : null;
            group.behavior.selectable = false;
            return group;
        }

        const command = SystemCommands.payload(candidate.action);
        const action = command ? root.actionDto(candidate.navigation ? "open-settings" : "run",
            candidate.action.label, command) : null;
        if (action) action.default = true;
        return root.nodeDto({
            id, label: candidate.title, subtitle: candidate.subtitle, icon: candidate.icon,
            iconColor: candidate.accent ? Config.styling[candidate.accent] : null,
            evaluationProfile: EvalProfiles.leafProfile({ strategies: [], evidence: ["provider-discovery"] }),
            actionList: action ? [action] : [], behavior: { selectable: !!action },
            dangerous: !!candidate.risk, risk: candidate.risk || null, meta
        });
    }

    function vpnScopeRoot(query, context) {
        const raw = context && context.directive ? context.directive.raw : "";
        const intent = VpnQuery.parse(raw);
        if (!intent)
            return null;
        const scope = { behavior: { providerDiscovery: true } };
        if (intent.kind === "settings") {
            const action = root.actionDto("open-settings", qsTr("Open settings"), { op: "open-vpn-settings" });
            return root.backendRootDto([row("settings", qsTr("VPN Settings"), action, 0.99)], scope);
        }
        function row(id, title, action, score, subtitle, evidence) {
            if (action) action.default = true;
            return root.nodeDto({ id: "desktop-actions:vpn-picker:" + id, label: title,
                subtitle: subtitle || "", icon: "network-vpn-symbolic",
                kind: action ? "backend-result" : "status", showWhenQueryEmpty: true,
                behavior: { selectable: !!action },
                evaluationProfile: EvalProfiles.leafProfile({ strategies: [], evidence: ["provider-discovery"] }),
                actionList: action ? [action] : [],
                meta: Object.assign({ recordUsage: false, discovery: { request: raw, score: score },
                    replaceQuery: action && action.payload && action.payload.replaceQuery || "" }, evidence || {})
            });
        }
        const connectDefault = root.actionDto("connect-default", qsTr("Connect to Default"),
            { service: "vpn", op: "connect", destination: "default" });
        connectDefault.default = true;
        if (intent.kind === "connect-default")
            return root.backendRootDto([row("destinations", qsTr("Connect to VPN"), connectDefault, 0.98,
                qsTr("Default"), { showSubtitle: true, actionHint: qsTr("Connect to Default") })], scope);
        const fixtureNetwork = TestMode.isActive && root.fixtureTree
            ? root.fixtureTree.find(group => group.id === "networking") : null;
        const fixtureVpn = fixtureNetwork && (fixtureNetwork.children || []).find(node => node.id === "networking_vpn");
        const destinations = fixtureVpn
            ? fixtureVpn.children.map(node => ({ id: node.id, label: node.title, value: node.action.destination }))
            : root.features.network.vpn.destinations || [];
        const resolution = VpnQuery.resolve(destinations, intent, root.vpnPathPolicy);
        const children = resolution.ranked.slice(0, root.maxResults).map((hit, index) => {
            const candidate = hit.item;
            const configured = candidate.kind === "default";
            return row(encodeURIComponent(candidate.id), configured ? qsTr("Default") : candidate.name,
                root.actionDto("connect", qsTr("Connect"), { service: "vpn", op: "connect", destination: candidate.value }),
                0.99 - hit.penalty - index * 0.005, configured ? qsTr("Nix-configured destination") : candidate.subtext,
                { queryPath: hit.path, pathPenalty: hit.penalty });
        });
        if (!children.length)
            children.push(row("empty", qsTr("No matching VPN destinations"), null, 0.9));
        const browse = intent.kind === "browse" ? root.actionDto("browse", qsTr("Browse destinations"),
            { replaceQuery: "vpn connect " }) : null;
        if (browse) browse.default = true;
        const defaultAction = intent.kind === "connect-browse" ? connectDefault : browse;
        const group = root.discoveryGroupDto(raw, "desktop-actions:vpn-picker:destinations",
            browse ? qsTr("Choose VPN destination") : qsTr("Connect to VPN"), children,
            0.98 - resolution.pathPenalty, defaultAction, "network-vpn-symbolic",
            intent.kind === "connect-browse" ? { meta: { actionHint: qsTr("Connect to Default") } } : undefined);
        return root.backendRootDto([group], scope);
    }

    function fixtureProfile() { return EvalProfiles.groupProfile(); }

    readonly property var fixtureTree: TestMode.isActive ? buildFixtureTree() : null

    function fixtureVpnProfile() { return EvalProfiles.switchProfile(); }

    function buildFixtureTree() {
        var path = TestMode.fixturePath("ACTIONS");
        var entries = TestMode.loadFixtureSync(path);
        if (!entries || entries.length === 0) return [];

        var groupBehaviors = {
            "Audio": { filterChildren: true, selectable: false }
        };

        var groups = {};
        var vpnDestinations = [];
        var vpnSwitchActions = {};
        for (var i = 0; i < entries.length; i++) {
            var entry = entries[i];
            var p = entry.path || [];
            if (p.length < 3) continue;

            var groupName = p[1];
            var itemName = p[p.length - 1];

            if (entry.type === "vpn-destination") {
                vpnDestinations.push({
                    id: entry.id,
                    aliases: [itemName.toLowerCase()],
                    title: itemName,
                    executable: true,
                    action: { service: "vpn", op: "connect", destination: entry.destinationValue }
                });
                continue;
            }

            var isSwitch = entry.type === "switch";

            if (!groups[groupName]) {
                var safeId = groupName.toLowerCase().replace(/[\s-]/g, "_");
                groups[groupName] = {
                    id: safeId,
                    aliases: [groupName.toLowerCase()],
                    title: groupName,
                    template: "flat-action-group",
                    behavior: groupBehaviors[groupName] || { filterChildren: true, selectable: true },
                    evaluationProfile: root.fixtureProfile(),
                    children: {}
                };
            }

            var itemKey = entry.type === "vpn-destination" ? "vpn" : itemName.toLowerCase().replace(/[\s-]/g, "_");
            if (entry.type !== "vpn-destination" && !groups[groupName].children[itemKey]) {
                groups[groupName].children[itemKey] = root.fixtureItemNode(entry, itemName, groupName);
            }

            if (isSwitch) {
                var actionKey = entry.id || entry.title.toLowerCase().replace(/[\s-]/g, "_");
                if (!vpnSwitchActions[actionKey]) {
                    vpnSwitchActions[actionKey] = {
                        id: actionKey,
                        title: entry.title,
                        state: entry.state !== undefined ? entry.state : null,
                        payload: { service: "test", op: "noop" }
                    };
                }
                var item = groups[groupName].children[itemKey];
                if (item) {
                    if (!item.switchActions) item.switchActions = {};
                    item.switchActions[entry.group || actionKey] = vpnSwitchActions[actionKey];
                }
            }
        }

        // Build VPN switch node with destinations as children
        if (vpnSwitchActions && Object.keys(vpnSwitchActions).length > 0) {
            var vpnNode = {
                id: "networking_vpn",
                aliases: ["vpn", "connect to"],
                title: "VPN",
                template: "switch",
                switchState: false,
                behavior: { filterChildren: true, depthPenalty: 1, exploration: { descend: false } },
                evaluationProfile: root.fixtureVpnProfile(),
                switchActions: vpnSwitchActions,
                children: vpnDestinations
            };
            if (groups["Networking"]) {
                groups["Networking"].children["vpn"] = vpnNode;
            }
        }

        var result = [];
        var groupOrder = ["Phenix", "Session", "Networking", "Audio", "Power", "Notifications"];
        var sorted = Object.keys(groups).sort(function(a, b) {
            var ai = groupOrder.indexOf(a);
            var bi = groupOrder.indexOf(b);
            return (ai >= 0 ? ai : 99) - (bi >= 0 ? bi : 99);
        });
        for (var gi = 0; gi < sorted.length; gi++) {
            var g = groups[sorted[gi]];
            var children = [];
            var itemKeys = Object.keys(g.children);
            itemKeys.sort();
            for (var ci = 0; ci < itemKeys.length; ci++) {
                children.push(g.children[itemKeys[ci]]);
            }
            g.children = children;
            result.push(g);
        }
        return result;
    }

    function fixtureItemNode(entry, itemName, groupName) {
        var safeGroup = groupName.toLowerCase().replace(/[\s-]/g, "_");
        var safeItem = itemName.toLowerCase().replace(/[\s-]/g, "_");
        var node = {
            id: safeGroup + "." + safeItem,
            aliases: [itemName.toLowerCase()],
            title: itemName,
            behavior: { filterChildren: true },
            executable: true,
            hasAction: true
        };

        if (entry.type === "switch") {
            node.template = "switch";
            node.switchActions = {};
            node.switchState = entry.state !== undefined ? entry.state : false;
        } else {
            node.action = { service: "test", op: "noop" };
            if (entry.risk) {
                node.risk = entry.risk;
                node.dangerous = true;
            }
            if (entry.semantics) {
                node.semantics = entry.semantics;
            }
        }
        return node;
    }

    function effectiveTreeRoots() {
        tracer.debug("effectiveTreeRoots", function() { return { testMode: TestMode.isActive, fixtureTree: !!(TestMode.isActive && root.fixtureTree) }; });
        if (TestMode.isActive && root.fixtureTree)
            return root.fixtureTree;

        return [].concat(
            phenixActions.roots({}),
            sessionActions.roots({}),
            screenshotActions.roots({}),
            root.shellScreenState ? dashboardActions.roots() : [],
            networkActions.roots({}),
            audioActions.roots({}),
            powerActions.roots({}),
            notificationActions.roots({})
        ).filter(Boolean);
    }

    function activate(result, action) {
        tracer.info("activate", function() { return { resultId: result ? result.id : null, service: action ? action.payload?.service : null, testMode: TestMode.isActive }; });
        if (TestMode.isActive)
            return;

        var payload = action && action.payload || {};
        if (payload.op === "open-vpn-settings") {
            root.shellScreenState?.openVpnSettings?.();
            return;
        }
        if (!payload.service)
            return;

        switch (payload.service) {
        case "desktop":
            runDesktopPayload(payload);
            break;
        }
    }

    function runDesktopPayload(payload) {
        if (payload.op === "exec" && payload.command) {
            Quickshell.execDetached({ command: payload.command });
        } else if (payload.op === "terminal") {
            if (payload.pausedTitle)
                launchTerminalPaused(payload.pausedTitle, payload.command || "");
            else
                launchTerminal(payload.command || "");
        } else if (payload.op === "devmode") {
            var enabled = payload.enabled === null || payload.enabled === undefined ? !(Quickshell.env("PHENIX_DEV") === "1" || Quickshell.env("DEVMODE") === "1") : !!payload.enabled;
            if (enabled)
                launchTerminalPaused(qsTr("Enable dev mode"), "if [ -x /run/current-system/specialisation/dev/bin/switch-to-configuration ]; then sudo /run/current-system/specialisation/dev/bin/switch-to-configuration test; else printf '%s\\n' 'dev specialization is not available'; exit 1; fi");
            else
                launchTerminalPaused(qsTr("Disable dev mode"), "sudo /run/current-system/bin/switch-to-configuration test");
        }
    }

    function launchTerminal(command) {
        root.launchApplication(["phenix-graphical-launch", "xdg-terminal-exec", "sh", "-lc", command], "");
    }

    function launchTerminalPaused(title, command) {
        var script = "printf '%s\\n\\n' " + shellQuote(title) + "; " + command + "; status=$?; printf '\\nPress Enter to close...'; read -r _; exit $status";
        launchTerminal(script);
    }

    function shellQuote(text) {
        return "'" + String(text || "").replace(/'/g, "'\\''") + "'";
    }
}
