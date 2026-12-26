pragma ComponentBehavior: Bound
import QtQml
import "../logic/DesktopIntent.js" as Intent
import "../logic/InteractionSemantics.js" as Semantics

// Owns Desktop Entry interpretation. Results describe candidates and typed
// actions; launching and cross-provider precedence are host responsibilities.
QtObject {
    readonly property int version: 1
    readonly property string providerId: "phenix.desktop-entries"
    readonly property string scope: "@app"
    required property var entries
    property int maxResults: 6

    property var snapshot: null
    readonly property var catalog: snapshot ? snapshot.catalog : (entries || []).map(entryCandidate)
    readonly property var indexed: snapshot ? snapshot.indexed : Intent.index(catalog)

    function key(entryId, actionId) {
        const encode = value => encodeURIComponent(value).replace(/[!'()*]/g, c =>
            "%" + c.charCodeAt(0).toString(16).toUpperCase());
        return "entry:" + encode(entryId) + (actionId ? ":" + encode(actionId) : "");
    }

    function actionTarget(entryId, actionId) {
        return JSON.stringify([entryId, actionId || ""]);
    }

    function entryCandidate(entry) {
        const children = (entry.actions || []).filter(action => action && action.id).map(action => ({
            id: key(entry.id, action.id), desktopActionId: action.id,
            aliases: [action.id, action.name].filter(Boolean),
            title: action.name || action.id, subtitle: entry.name, icon: action.icon || "system-run-symbolic",
            action: { verb: "launch-desktop-entry", target: actionTarget(entry.id, action.id) }
        }));
        return {
            id: key(entry.id), entryId: entry.id, title: entry.name, genericName: entry.genericName,
            aliases: entry.keywords || [], subtitle: entry.genericName || entry.comment || null,
            icon: entry.icon || "application-x-executable", children: children,
            action: { verb: "launch-desktop-entry", target: actionTarget(entry.id, ""), label: qsTr("Open") }
        };
    }

    function search(request) {
        return interpret(request) || [];
    }

    // Null means "not a special interpretation"; the compatibility adapter
    // may still use ordinary indexed entry matching. Explicit v1 fixtures do
    // not opt into legacy fallback, so null becomes an empty scoped result.
    function declaredDesktopActions(app) {
        return ((app && app.children) || []).map(action => Object.assign({}, action));
    }

    function newInstanceAction(app) {
        const declared = declaredDesktopActions(app);
        return declared.find(action => Semantics.actionRole({
            id: action.desktopActionId || action.id,
            label: action.title || action.label || ""
        }) === "new-instance") || null;
    }

    function appCapabilities(app) {
        const declared = declaredDesktopActions(app);
        return {
            declaredActions: declared,
            newInstanceAction: newInstanceAction(app),
            hasDesktopActions: declared.length > 0
        };
    }

    function interpret(request) {
        const resolved = Intent.resolve(indexed, request.text, request.browse);
        if (!resolved) return null;
        if (resolved.mode === "actions") return qualifiedActions(resolved.matches, request);
        const ambiguous = resolved.entries.length > 1;
        const typo = resolved.mode === "typo";
        const companion = resolved.mode === "companion";
        const exactName = resolved.exactName === true;
        const evidence = matchEvidence(request.tokens, typo || companion || resolved.mode === "suggestion" ? "fuzzy" : exactName ? "exact" : "prefix");
        return resolved.entries.map(entry => {
            const app = entry.app;
            return Object.assign({}, app, appCapabilities(app), {
                children: resolved.browse ? app.children : [],
                subtitle: typo ? qsTr("Spelling suggestion") : ambiguous ? app.entryId : app.subtitle,
                evidence, explicitSelection: ambiguous || resolved.mode !== "apps",
                compatibility: { shape: "owner", ambiguous, exactAppName: exactName,
                    suggestionScore: entry.suggestionScore, fallbackCompanion: companion, spellingSuggestion: typo }
            });
        });
    }

    function matchEvidence(tokens, quality) {
        return (tokens || []).map((_, index) => ({ token: index, quality: quality }));
    }

    function qualifiedActions(matches, request) {
        const ambiguous = matches.length > 1;
        const competitive = matches.map((hit, index) => ({ hit, index })).sort((a, b) =>
            b.hit.rank - a.hit.rank || a.hit.entry.app.entryId.localeCompare(b.hit.entry.app.entryId) || a.index - b.index)
            .map(item => item.hit);
        const visible = new Set(competitive.slice(0, maxResults));
        const byApp = new Map();
        for (const hit of competitive) {
            const id = hit.entry.app.entryId;
            if (!byApp.has(id)) byApp.set(id, []);
            byApp.get(id).push(hit);
        }
        // A verified action can resolve a typo in its owner. An ambiguous
        // interpretation requires choice before the visible candidates are capped.
        const evidence = matchEvidence(request.tokens, "prefix");
        return Array.from(byApp.values()).filter(hits => hits.some(hit => visible.has(hit))).map(hits => {
            const { app } = hits[0].entry;
            const sharedName = competitive.some(hit => hit.entry.app.entryId !== app.entryId && hit.entry.title === hits[0].entry.title);
            if (hits.length > 1) {
                const shown = hits.filter(hit => visible.has(hit)).map(hit => hit.action);
                return Object.assign({}, app, appCapabilities(app), { kind: "heading", action: null, children: shown,
                    subtitle: sharedName ? app.entryId : app.subtitle,
                    evidence, explicitSelection: true,
                    compatibility: { shape: "action-group", sharedName } });
            }
            const action = hits[0].action;
            return Object.assign({}, action, appCapabilities(app), {
                entryId: app.entryId,
                subtitle: sharedName ? qsTr("%1 · %2").arg(app.title).arg(app.entryId) : app.title,
                evidence, explicitSelection: ambiguous, compatibility: { shape: "direct-action" }
            });
        });
    }

    function resolveTarget(target) {
        try {
            const pair = JSON.parse(target);
            if (!Array.isArray(pair) || pair.length !== 2 || typeof pair[0] !== "string"
                || !pair[0] || typeof pair[1] !== "string") return null;
            const [entryId, desktopActionId] = pair;
            // The visible snapshot may predate an uninstall or an action change.
            const app = (entries || []).find(candidate => candidate.id === entryId);
            if (!app || (desktopActionId && !(app.actions || []).some(child => child?.id === desktopActionId)))
                return null;
            return { entryId, desktopActionId };
        } catch (_) {
            return null;
        }
    }
}
