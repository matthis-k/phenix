import QtQml
import Quickshell
import qs.services
import "../logic/DebugLogger.js" as DebugLogger
import "../logic/DesktopLaunch.js" as DesktopLaunch
import "../providers" as Providers
import "../logic/EvaluationProfiles.js" as EvalProfiles
import "../logic/InteractionSemantics.js" as Semantics

ModelTreeBackendBase {
    id: root
    required property var applicationEntries

    // Injected by the visible launcher to acquire an activation token.
    property bool allowDesktopActivation: !TestMode.isActive
    property var launchApplication: (command, desktopId) => Quickshell.execDetached({ command: command })
    property var copyText: value => Quickshell.execDetached({ command: ["wl-copy", value] })

    readonly property var tracer: Logger.scope("backend.desktop", { category: "backend" })
    readonly property var prof: Profiler.scope("backend.desktop", { category: "backend" })

    category: qsTr("Applications")

    backendId: "desktop"
    name: qsTr("Desktop Applications")
    helpTitle: qsTr("Applications")
    helpDescription: qsTr("Search desktop entries")
    helpIcon: "application-x-executable"
    helpPrefixes: ["@app", "@apps", "@desktop"]
    priority: 80
    maxResults: 6
    routes: [
        { prefix: "@app", priority: 80, combine: "exclusive", afterEmpty: "stop" },
        { prefix: "@apps", priority: 80, combine: "exclusive", afterEmpty: "stop" },
        { prefix: "@desktop", priority: 80, combine: "exclusive", afterEmpty: "stop" },
        { priority: 0, combine: "shared", afterEmpty: "stop" }
    ]

    treeRoots: appTree
    scopedRootProvider: scopedAppRoot

    property bool backgroundIndex: false
    signal catalogPublished()
    readonly property var emptySnapshot: ({ catalog: [], indexed: [] })
    property DesktopCatalogIndex catalogIndex: DesktopCatalogIndex {
        backend: root
        entries: root.backgroundIndex ? root.provider.entries : null
        onPublished: root.catalogPublished()
    }
    readonly property var appTree: [provider.snapshot?.group || appGroup(provider.catalog.map(entryNode), provider.catalog.length)]
    onTreeRootsChanged: root.invalidateCompositeRootCache()

    property Providers.DesktopEntriesProvider provider: Providers.DesktopEntriesProvider {
        entries: TestMode.isActive ? root.fixtureApps : root.applicationEntries
        snapshot: root.backgroundIndex ? (root.catalogIndex.current || root.emptySnapshot) : null
        maxResults: root.maxResults
    }

    readonly property var fixtureApps: TestMode.isActive ? loadFixtureApps() : []

    function loadFixtureApps() {
        var path = TestMode.fixturePath("DESKTOP");
        var data = TestMode.loadFixtureSync(path);
        if (!data) return [];
        return data.map(function(f) { return {
            id: f.desktopName || (f.name ? f.name.toLowerCase().replace(/[\s-]/g, "_") + ".desktop" : "unknown.desktop"),
            name: f.name || f.id || "",
            genericName: f.genericName || null,
            comment: null,
            icon: f.icon || "application-x-executable",
            actions: f.actions || [],
            noDisplay: false,
            categories: f.categories || [],
            command: f.executable ? [f.executable] : []
        };});
    }

    function appProfile() { return EvalProfiles.appProfile(); }
    function visualRootProfile() { return EvalProfiles.visualRootProfile(); }

    function debugLog(category, message, data) {
        if (root.controller && root.controller.debugEnabled)
            DebugLogger.log(category, message, data);
    }

    function appGroup(children, count) {
        return {
            template: count ? "action-group" : "",
            id: "apps",
            title: qsTr("Applications"),
            subtitle: qsTr("%1 apps").arg(count),
            icon: "application-x-executable",
            result: false,
            behavior: { visualRoot: true },
            evaluationProfile: visualRootProfile(),
            children: children
        };
    }

    function scopedAppRoot(query, context) {
        if (!query) return null;
        if (root.isEmptyScope(query, context)) return root.hintRoot(qsTr("Type the name of an app"), context);
        const candidates = provider.interpret({ text: query.raw, browse: query.lastTokenEmpty,
            tokens: (query.tokens || []).map(token => token.normalized) });
        if (!candidates) return provider.snapshot?.tree || null;
        const request = context?.directive?.raw ?? query.raw;
        return root.backendRootDto(candidates.map(candidate => legacyResult(candidate, request)),
            { behavior: { providerDiscovery: true } });
    }

    function desktopPayload(entryId, desktopActionId) {
        return desktopActionId ? { entryId: entryId, actionId: desktopActionId, desktopActionId: desktopActionId }
            : { actionId: "open", entryId: entryId };
    }

    function withInteractions(node, interactions) {
        if (!node || !interactions || Object.keys(interactions).length === 0)
            return node;
        node.interactions = interactions;
        return node;
    }

    function declaredActionsFor(candidate) {
        if (candidate && candidate.declaredActions)
            return candidate.declaredActions;
        return (candidate && candidate.children) || [];
    }

    function appInteractions(candidate, visibleChildren) {
        const out = {};
        const entryId = candidate && candidate.entryId ? candidate.entryId : "";
        if (entryId) {
            const commandPayload = desktopPayload(entryId, candidate.desktopActionId || "");
            out["copy-command"] = {
                label: qsTr("Copy launch command"),
                recipe: [["backend-action", { actionId: "copy-launch-command", payload: commandPayload }]],
                dismiss: "keep",
                indicator: false
            };
        }

        const declared = declaredActionsFor(candidate);
        const newAction = candidate.newInstanceAction
            || declared.find(action => Semantics.actionRole({
                id: action.desktopActionId || action.id,
                label: action.title || action.label || ""
            }) === "new-instance") || null;
        if (newAction && newAction.desktopActionId && newAction.desktopActionId !== candidate.desktopActionId) {
            out.secondary = {
                label: newAction.title || qsTr("New Instance"),
                recipe: [["backend-action", {
                    actionId: newAction.desktopActionId,
                    payload: desktopPayload(entryId, newAction.desktopActionId)
                }]],
                dismiss: "dismiss"
            };
        }

        for (const action of declared) {
            const actionId = action.desktopActionId || action.id || "";
            if (!actionId || actionId === newAction?.desktopActionId || actionId === candidate.desktopActionId)
                continue;
            const role = Semantics.actionRole({ id: actionId, label: action.title || action.label || "" });
            if (["settings", "related-resource", "remove"].indexOf(role) < 0 || out[role])
                continue;
            out[role] = {
                label: action.title || action.label || role,
                recipe: [["backend-action", {
                    actionId: actionId,
                    payload: desktopPayload(entryId, actionId)
                }]],
                dismiss: role === "settings" || role === "related-resource" || role === "remove" ? "dismiss" : "keep"
            };
        }

        const shape = candidate.compatibility && candidate.compatibility.shape;
        if (!visibleChildren && shape === "owner" && candidate.hasDesktopActions === true && entryId) {
            out.expand = {
                label: qsTr("Show actions"),
                recipe: [["edit-query", { mode: "append", text: " " }]],
                dismiss: "keep",
                indicator: true
            };
        }
        return out;
    }

    function discoveryActionRows(candidate, request, explicitSelection) {
        const id = "desktop:apps:" + candidate.entryId;
        const declared = candidate.children;
        return declared.map((action, index) => root.nodeDto({
            id: id + ":" + action.desktopActionId,
            label: action.title, icon: action.icon,
            evaluationProfile: EvalProfiles.leafProfile({ strategies: [], evidence: ["provider-discovery"] }),
            actionList: [root.actionDto(action.desktopActionId, action.title, desktopPayload(candidate.entryId, action.desktopActionId))],
            // Keep the Desktop Entry's declared order, including for ties.
            meta: { explicitSelection, discovery: { request, score: 0.96 - 0.4 * index / declared.length } }
        }));
    }

    // Preserve row IDs and old evidence weighting until the common ranker is
    // ready. Matching and group shape are determined once by the provider.
    function legacyResult(candidate, request) {
        const shape = candidate.compatibility;
        if (shape.shape === "direct-action") {
            const activate = root.actionDto("open-app-action", candidate.title,
                desktopPayload(candidate.entryId, candidate.desktopActionId));
            activate.default = true;
            return withInteractions(root.nodeDto({
                id: "desktop:" + candidate.entryId + ":" + candidate.desktopActionId,
                label: candidate.title, subtitle: candidate.subtitle, icon: candidate.icon,
                evaluationProfile: EvalProfiles.leafProfile({ strategies: [], evidence: ["provider-discovery"] }),
                actionList: [activate],
                meta: { showSubtitle: true, explicitSelection: candidate.explicitSelection,
                    actionHint: qsTr("Run"), discovery: { request, score: 0.99 } }
            }), appInteractions(candidate, true));
        }

        const id = "desktop:apps:" + candidate.entryId;
        if (shape.shape === "action-group") {
            const actions = discoveryActionRows(candidate, request, true);
            return withInteractions(root.discoveryGroupDto(request, id, candidate.title, actions, 0.99, null, candidate.icon, {
                subtitle: candidate.subtitle, showSubtitle: shape.sharedName, maxChildren: actions.length
            }), appInteractions(candidate, true));
        }

        const actions = discoveryActionRows(candidate, request, shape.ambiguous);
        const open = root.actionDto("open", qsTr("Open"), desktopPayload(candidate.entryId, ""));
        open.default = true;
        const options = { exactAppName: shape.exactAppName, explicitSelection: candidate.explicitSelection,
            fallbackCompanion: shape.fallbackCompanion, spellingSuggestion: shape.spellingSuggestion };
        if (actions.length)
            return withInteractions(root.discoveryGroupDto(request, id, candidate.title, actions, shape.suggestionScore ?? 0.99, open, candidate.icon, {
                subtitle: candidate.subtitle, maxChildren: actions.length, recordUsage: true, showSubtitle: shape.ambiguous, meta: options
            }), appInteractions(candidate, true));
        return withInteractions(root.nodeDto({
            id, label: candidate.title, subtitle: candidate.subtitle, icon: candidate.icon,
            evaluationProfile: EvalProfiles.leafProfile({ strategies: [], evidence: ["provider-discovery"] }),
            actionList: [open],
            meta: Object.assign({ showSubtitle: shape.ambiguous || shape.spellingSuggestion,
                discovery: { request, score: shape.fallbackCompanion ? 0.12 : (shape.suggestionScore ?? 0.99) } }, options)
        }), appInteractions(candidate, false));
    }

    function entryNode(candidate) {
        const base = {
            id: candidate.entryId, title: candidate.title, genericName: candidate.genericName,
            aliases: candidate.aliases, subtitle: candidate.subtitle, icon: candidate.icon,
            action: desktopPayload(candidate.entryId, ""), evaluationProfile: appProfile(),
            behavior: { filterChildren: true, depthPenalty: 0.35 }
        };
        if (candidate.children.length) {
            base.behavior.intentProjection = {
                subjects: "children", requireParentMatch: true, minParentScore: 0.05, minSubjectScore: 0.18,
                minResidualCoverage: 1, unusedTokenPenalty: 0.1
            };
            base.children = candidate.children.map(action => ({
                id: action.desktopActionId, aliases: action.aliases, title: action.title,
                subtitle: action.subtitle, icon: action.icon,
                action: desktopPayload(candidate.entryId, action.desktopActionId)
            }));
        }
        return base;
    }

    function activate(result, action) {
        tracer.info("activate", function() { return { resultId: result ? result.id : null, entryId: result ? result.metadata?.desktopEntry : null, testMode: TestMode.isActive }; });
        if (action && action.id === "copy-launch-command") {
            const payload = action.payload || {};
            const entryId = payload.entryId || "";
            if (!entryId)
                return false;
            const command = DesktopLaunch.command(entryId, payload.desktopActionId || "");
            root.copyText(command.join(" "));
            return true;
        }
        if (!root.allowDesktopActivation) {
            root.debugLog("desktop-launch", "Test mode: skipping desktop activation", {
                resultId: result ? result.id : null
            });
            return;
        }
        const metadata = result ? result.metadata || {} : {};
        const cmdAction = (action && action.payload) || (metadata.action && metadata.action.payload) || metadata.action || {};
        const entryId = metadata.desktopEntry || cmdAction.entryId;
        if (!entryId) {
            root.debugLog("desktop-launch", "Desktop entry not found", {
                resultId: result ? result.id : null,
                entryId: entryId || null,
                actionId: cmdAction.actionId || null
            });
            return;
        }

        const actionId = cmdAction.desktopActionId;
        const live = provider.resolveTarget(provider.actionTarget(entryId, actionId));
        if (!live) return false;
        root.launchApplication(DesktopLaunch.command(live.entryId, live.desktopActionId), live.entryId);
        return true;
    }
}
