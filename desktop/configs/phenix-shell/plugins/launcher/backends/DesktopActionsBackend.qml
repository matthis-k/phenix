import QtQml
import Quickshell
import qs.services
import "actions" as Actions
import "../providers" as Providers
import "../logic/SystemActionCommands.js" as SystemCommands
import "../../../services/domains" as Model
import "../logic/EntryData.js" as EntryData
import "../logic/EvaluationProfiles.js" as EvalProfiles

TreeBackendBase {
    id: root
    required property Model.FeatureSet features
    required property Model.DashboardNavigation dashboardNavigation

    // Injected by the visible launcher to acquire an activation token.
    property var launchApplication: (command, desktopId) => Quickshell.execDetached({ command: command })

    readonly property var tracer: Logger.scope("backend.desktopActions", { category: "backend" })
    readonly property var prof: Profiler.scope("backend.desktopActions", { category: "backend" })

    property var shellScreenState: null
    // What plugins put in the slot "launcher.actions". Each has:
    //   service       the name in its actions' payloads, which execute(payload) runs
    //   changed()     a signal that its results are out of date
    // and may have:
    //   scopeRoot(query, context, host)   its answer to a query, or null
    //   route         the queries it answers alone, or a list of them
    //   help          its entry in the list of sources: `backendId`, `enabled`, `helpTitle`,
    //                 `helpDescription`, `helpIcon`, `helpPrefixes`
    //   roots(host)   its groups in the tree, networkNode(host) its entry under
    //                 Networking, which the network plugin adds
    //   controls      the `control.target` names of its sliders and switches, with
    //                 readControl(control) for the state and writeControl(control, value).
    //                 The state has `value`, `enabled`, `sliderTint`, and may have
    //                 `icon`, `tint`, `muted`, `nodeId`. It is null for a missing device.
    // `host` is this backend, for its *Dto functions, `profiles` and the
    // functions from queryText() to intentRoot().
    property var extensions: []
    readonly property var profiles: ({ leaf: EvalProfiles.leafProfile, group: EvalProfiles.groupProfile, switcher: EvalProfiles.switchProfile })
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
    routes: [].concat(...extensions.map(extension => extension.route ?? []), [
        { prefix: ":", priority: 120, combine: "exclusive", afterEmpty: "fallthrough" },
        { priority: 0, combine: "shared", afterEmpty: "stop" }
    ])

    property QtObject phenixActions: Actions.PhenixActions {}
    property QtObject sessionActions: Actions.SessionActions {}
    property Providers.SystemActionsProvider systemActions: Providers.SystemActionsProvider {}
    property QtObject screenshotActions: Actions.ScreenshotActions { choices: root.systemActions.screenshotChoices }
    property QtObject dashboardActions: Actions.DashboardActions { navigation: root.dashboardNavigation }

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

    Instantiator {
        model: root.features.added
        Connections { required property var modelData; target: modelData.domain; function onPageGlyphChanged() { root.refreshActive(); } }
    }
    Instantiator {
        model: root.extensions
        Connections { required property var modelData; target: modelData; function onChanged() { root.refreshActive(); } }
    }

    function scopeRoot(query, context) {
        if (root.isEmptyScope(query, context) && context.directive.prefix === ":") return groupList(query, context);
        for (const extension of root.extensions) {
            const result = extension.scopeRoot?.(query, context, root);
            if (result) return result;
        }
        const candidates = query && systemActions.interpret({
            text: query.raw, browse: query.lastTokenEmpty,
            tokens: (query.tokens || []).map(token => token.normalized)
        });
        return candidates ? root.intentRoot(candidates, query, context) : null;
    }

    // ":" alone: every group, which Enter opens.
    function groupList(query, context) {
        return root.intentRoot(root.effectiveTreeRoots().map(group => {
            const display = EntryData.displayFor(group);
            return { id: "group." + group.id, title: display.title, subtitle: display.subtitle,
                icon: display.icon, iconColor: display.iconColor, actionLabel: qsTr("Open"),
                payload: { replaceQuery: ":" + display.title.toLowerCase() + " " } };
        }), query, context);
    }

    function queryText(query) { return systemActions.normalize(query?.raw); }

    // Whether there is a dashboard with this page.
    function hasPage(tab) { return !!root.shellScreenState && root.dashboardNavigation.tabOrder.includes(tab); }

    // The key that opens a result's page of the dashboard, if there is one.
    function pageInteractions(label, payload) {
        return root.hasPage(payload.tab) ? { settings: { label, recipe: [["run-service", payload]], dismiss: "dismiss" } } : {};
    }

    function pageIntent(tab, title, icon, accent) {
        return root.hasPage(tab) ? { id: "dashboard." + tab, title, subtitle: qsTr("Quick Settings"), icon, accent,
            navigation: true, actionLabel: qsTr("Open settings"), payload: { service: "dashboard", tab } } : null;
    }

    // An answer to exactly this query. An intent has `id`, `title`, `subtitle`,
    // `icon`, `accent`, `payload`, `actionLabel`; see intentNode for the rest.
    function intentRoot(intents, query, context) {
        const request = context?.directive?.raw ?? query.raw;
        const nodes = intents.filter(Boolean).map(intent => intentNode(intent, request));
        return nodes.length ? root.backendRootDto(nodes, { behavior: { providerDiscovery: true } }) : null;
    }

    function intentNode(candidate, request, explicitSelection = false, score = 0.99) {
        const id = "desktop-actions:" + candidate.id.replace(/\./g, ":");
        const meta = { explicitSelection: explicitSelection || candidate.explicitSelection === true,
            exactNavigation: candidate.navigation === true, exactSystemIntent: candidate.exactSystemIntent === true,
            showSubtitle: !!candidate.subtitle, replaceQuery: candidate.payload?.replaceQuery ?? "", discovery: { request, score } };
        if (candidate.kind === "heading") {
            const children = candidate.children.map((child, index) =>
                intentNode(child, request, true, 0.96 - 0.04 * index));
            const group = root.discoveryGroupDto(request, id, candidate.title, children, score, null, candidate.icon, {
                maxChildren: children.length, meta
            });
            group.iconColor = candidate.accent ? Config.styling[candidate.accent] : null;
            group.behavior.selectable = false;
            return group;
        }

        const command = candidate.payload ?? SystemCommands.payload(candidate.action);
        const action = command ? root.actionDto(candidate.navigation ? "open-settings" : "run",
            candidate.actionLabel ?? candidate.action.label, command) : null;
        if (action) action.default = true;
        return root.nodeDto({
            id, kind: action ? "backend-result" : "status", label: candidate.title, subtitle: candidate.subtitle, icon: candidate.icon,
            iconColor: candidate.accent ? Config.styling[candidate.accent] : candidate.iconColor ?? null,
            evaluationProfile: EvalProfiles.leafProfile({ strategies: [], evidence: ["provider-discovery"] }),
            actionList: action ? [action] : [], behavior: { selectable: !!action },
            dangerous: !!candidate.risk, risk: candidate.risk || null, meta
        });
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
            ...extensions.map(extension => extension.roots?.(root) ?? [])
        ).filter(Boolean);
    }

    function activate(result, action) {
        tracer.info("activate", function() { return { resultId: result ? result.id : null, service: action ? action.payload?.service : null, testMode: TestMode.isActive }; });
        if (TestMode.isActive)
            return;

        // Payloads with a service go to LauncherServiceCommands instead.
        const payload = action?.payload ?? {};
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
        } else {
            return false;
        }
        return true;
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
