import Quickshell
import qs.services
import "../logic/DebugLogger.js" as DebugLogger
import "../logic/EvaluationProfiles.js" as EvalProfiles

ModelTreeBackendBase {
    id: root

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
        { prefix: "@app", priority: 80, combine: "exclusive", afterEmpty: "fallthrough" },
        { prefix: "@apps", priority: 80, combine: "exclusive", afterEmpty: "fallthrough" },
        { prefix: "@desktop", priority: 80, combine: "exclusive", afterEmpty: "fallthrough" },
        { priority: 0, combine: "shared", afterEmpty: "stop" }
    ]

    treeRoots: appTree
    scopedRootProvider: exactAppActionRoot

    readonly property var appTree: buildAppTree()

    readonly property var fixtureApps: TestMode.isActive ? loadFixtureApps() : []

    function loadFixtureApps() {
        var path = TestMode.fixturePath("DESKTOP");
        var data = TestMode.loadFixtureSync(path);
        if (!data) return [];
        return data.map(function(f) { return {
            id: f.desktopName || (f.name ? f.name.toLowerCase().replace(/[\s-]/g, "_") + ".desktop" : "unknown.desktop"),
            name: f.name || f.id || "",
            genericName: null,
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

    function skipEntry(entry) {
        if (entry.noDisplay || !entry.name)
            return true;
        const cats = (entry.categories || []).map(c => c.toLowerCase());
        if (cats.indexOf("consoleonly") >= 0 || cats.indexOf("screensaver") >= 0)
            return true;
        return false;
    }

    function buildAppTree() {
        const entries = TestMode.isActive ? root.fixtureApps : (DesktopEntries.applications.values || []);
        tracer.debug("buildAppTree", function() { return { entryCount: entries ? entries.length : 0, testMode: TestMode.isActive }; });
        const children = [];
        for (const entry of entries) {
            if (skipEntry(entry))
                continue;
            children.push(entryNode(entry));
        }
        return [{
            id: "apps",
            title: qsTr("Applications"),
            subtitle: qsTr("%1 apps").arg(children.length),
            icon: "application-x-executable",
            result: false,
            behavior: { visualRoot: true },
            evaluationProfile: visualRootProfile(),
            children: children
        }];
    }

    function exactAppActionRoot(query, context) {
        const normalize = value => String(value || "").trim().toLowerCase().replace(/[-_\s]+/g, " ");
        const terms = normalize(query?.raw);
        if (!terms.includes(" "))
            return null;
        const matching = [];
        for (const app of appTree[0]?.children || []) {
            const name = normalize(app.title);
            if (!terms.startsWith(name + " "))
                continue;
            const subject = terms.slice(name.length + 1);
            for (const action of app.children || []) {
                if ([action.title, ...(action.aliases || [])].some(alias => normalize(alias) === subject))
                    matching.push({ app, action });
            }
        }
        if (matching.length !== 1)
            return null;
        const { app, action } = matching[0];
        const activateAction = root.actionDto("open-app-action", action.title, action.action);
        activateAction.default = true;
        const row = root.nodeDto({
            id: "desktop:" + app.id + ":" + action.id,
            label: action.title, subtitle: app.title, icon: action.icon,
            evaluationProfile: EvalProfiles.leafProfile({ strategies: [], evidence: ["provider-discovery"] }),
            actionList: [activateAction],
            meta: { discovery: { request: context?.directive?.raw ?? query.raw, score: 0.99 } }
        });
        return root.backendRootDto([row], { behavior: { providerDiscovery: true } });
    }

    function entryNode(entry) {
        const rawActions = entry.actions;
        const actions = [];
        if (rawActions) {
            for (var ai = 0; ai < rawActions.length; ai += 1) {
                if (rawActions[ai] && rawActions[ai].id)
                    actions.push(rawActions[ai]);
            }
        }
        const base = {
            id: entry.id,
            title: entry.name,
            subtitle: entry.genericName || entry.comment || null,
            icon: entry.icon || "application-x-executable",
            action: { actionId: "open", entryId: entry.id },
            evaluationProfile: appProfile(),
            behavior: { filterChildren: true, depthPenalty: 0.35 }
        };
        if (actions.length > 0) {
            base.behavior = Object.assign({}, base.behavior, {
                intentProjection: {
                    subjects: "children",
                    requireParentMatch: true,
                    minParentScore: 0.05,
                    minSubjectScore: 0.18,
                    minResidualCoverage: 1,
                    unusedTokenPenalty: 0.1
                }
            });
            base.children = actions.map(function(action) {
                return {
                    id: action.id,
                    aliases: [action.id, action.name].filter(Boolean),
                    title: action.name || action.id,
                    subtitle: entry.name,
                    icon: action.icon || entry.icon || "application-x-executable",
                    action: { entryId: entry.id, actionId: action.id }
                };
            });
        }
        return base;
    }

    function activate(result, action) {
        tracer.info("activate", function() { return { resultId: result ? result.id : null, entryId: result ? result.metadata?.desktopEntry : null, testMode: TestMode.isActive }; });
        if (TestMode.isActive) {
            root.debugLog("desktop-launch", "Test mode: skipping desktop activation", {
                resultId: result ? result.id : null
            });
            return;
        }
        const metadata = result ? result.metadata || {} : {};
        const cmdAction = (action && action.payload) || (metadata.action && metadata.action.payload) || metadata.action || {};
        const entryId = metadata.desktopEntry || cmdAction.entryId;
        const entry = entryId ? DesktopEntries.byId(entryId) : null;
        if (!entry) {
            root.debugLog("desktop-launch", "Desktop entry not found", {
                resultId: result ? result.id : null,
                entryId: entryId || null,
                actionId: cmdAction.actionId || null
            });
            return;
        }

        const actionId = cmdAction.actionId || (action ? action.id : null);
        const command = ["systemd-run", "--user", "--scope", "--collect", "--",
            "phenix-desktop-launch", entry.id];
        if (actionId && actionId !== "open" && actionId !== "run")
            command.push(actionId);
        Quickshell.execDetached({ command: command });
    }
}
