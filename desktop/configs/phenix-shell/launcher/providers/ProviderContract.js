// Version 1: the launcher owns routing, projection, selection and dispatch.
// This module also runs without QML for provider authoring and fixture replay.
var VERSION = 1;
var keyPattern = /^[a-z0-9][a-z0-9._-]{0,95}$/;
var nodeKeyPattern = /^[A-Za-z0-9][A-Za-z0-9._:%-]{0,511}$/;
var scopePattern = /^@[a-z][a-z0-9-]{0,31}$/;
var qualities = { exact: 3, prefix: 2, fuzzy: 1 };

function text(value, limit) {
    return typeof value === "string" && value.length <= limit ? value : "";
}

function matchScope(registrations, backends, raw, reservedScopes) {
    var head = /^\s*(@[a-z][a-z0-9-]{0,31})(?=\s|$)/.exec(raw);
    if (!head) return null;
    var scope = head[1];
    if ((reservedScopes || []).indexOf(scope) !== -1 || (backends || []).some(function(b) {
        return b && (b.helpPrefixes || []).indexOf(scope) !== -1;
    })) return null;
    var owners = (registrations || []).filter(function(r) {
        return r && r.provider && r.provider.scope === scope;
    });
    if (!owners.length) return null;
    var registration = owners.length === 1 ? owners[0] : null;
    var provider = registration && registration.provider;
    if (!provider || provider.version !== VERSION || !keyPattern.test(text(provider.providerId, 96))
        || !scopePattern.test(scope) || (registrations || []).filter(function(r) {
            return r && r.provider && r.provider.providerId === provider.providerId;
        }).length !== 1) registration = null;
    var remainder = raw.slice(head[0].length).replace(/^\s+/, "");
    return {
        scope: scope, registration: registration,
        request: { raw: raw, text: remainder.trim(), browse: /\s$/.test(raw),
            tokens: remainder.trim() ? remainder.trim().toLowerCase().split(/\s+/) : [] }
    };
}

function evidenceOrder(evidence, count) {
    var highest = Object.create(null);
    if (!Array.isArray(evidence) || !count) return 0;
    for (var i = 0; i < Math.min(evidence.length, count * 4); ++i) {
        var match = evidence[i];
        if (!match || !Number.isInteger(match.token) || match.token < 0 || match.token >= count)
            continue;
        var tier = Object.prototype.hasOwnProperty.call(qualities, match.quality) ? qualities[match.quality] : 0;
        highest[match.token] = Math.max(highest[match.token] || 0, tier);
    }
    var order = 3;
    for (var token = 0; token < count; ++token) order = Math.min(order, highest[token] || 0);
    return order;
}

function fieldEvidence(tokens, label) {
    var words = String(label || "").toLowerCase().split(/\s+/);
    var matches = [];
    // A word in the label can satisfy at most one query token.
    tokens.forEach(function(token, index) {
        var at = words.indexOf(token);
        var quality = "exact";
        if (at === -1) {
            at = words.findIndex(function(word) { return word.indexOf(token) === 0; });
            quality = "prefix";
        }
        if (at === -1) return;
        words.splice(at, 1);
        matches.push({ token: index, quality: quality });
    });
    return matches;
}

function isGranted(registration, verb) {
    var handlers = registration && registration.handlers;
    return !!handlers && Object.prototype.hasOwnProperty.call(handlers, verb)
        && typeof handlers[verb] === "function";
}

function addContributedChildren(raw, registration, ids, budget, depth, children) {
    var point = text(raw.contributionPoint, 96);
    var provider = registration.provider;
    var declared = provider.contributionPoints;
    if (!keyPattern.test(point) || !Array.isArray(declared) || declared.indexOf(point) === -1) return;
    var packs = Array.isArray(registration.contributions) ? registration.contributions.slice(0, 32) : [];
    var ownerId = provider.providerId;
    var applicable = packs.filter(function(pack) {
        return pack && keyPattern.test(text(pack.id, 96)) && pack.owner === ownerId
            && pack.version === VERSION && pack.point === point && Array.isArray(pack.actions);
    });
    applicable.sort(function(a, b) { return a.id === b.id ? 0 : a.id < b.id ? -1 : 1; });
    applicable.forEach(function(pack, index) {
        if (applicable[index - 1]?.id === pack.id || applicable[index + 1]?.id === pack.id) return;
        for (var i = 0; i < pack.actions.length && budget.remaining > 0; ++i) {
            var addition = pack.actions[i];
            if (!addition || !keyPattern.test(text(addition.id, 96))
                || !isGranted(registration, text(addition.verb, 96))) {
                budget.remaining--;
                continue;
            }
            // A data-only contributor may append a leaf, not patch the owner
            // or inject children, target IDs, a replacement default or policy.
            var child = normalizeNode({
                id: raw.id + ".ext." + pack.id + "." + addition.id,
                title: addition.title, subtitle: addition.subtitle, icon: addition.icon,
                action: { verb: addition.verb, target: text(raw.contributionTarget, 512) }
            }, registration, ids, budget, depth + 1);
            if (child) children.push(child);
        }
    });
}

function normalizeNode(raw, registration, ids, budget, depth) {
    if (budget.remaining-- <= 0 || !raw || typeof raw !== "object" || depth > 4) return null;
    var id = text(raw.id, 512), label = text(raw.title, 160);
    if (!nodeKeyPattern.test(id) || !label || ids[id]) return null;
    ids[id] = true;
    var children = [];
    if (Array.isArray(raw.children)) for (var i = 0; i < raw.children.length && budget.remaining > 0; ++i) {
        var child = normalizeNode(raw.children[i], registration, ids, budget, depth + 1);
        if (child) children.push(child);
    }
    addContributedChildren(raw, registration, ids, budget, depth, children);
    var actions = Object.create(null);
    var defaultAction = "";
    if (raw.kind === "delegate") {
        var chosen = children.find(function(item) { return item.id === raw.defaultChild && !item.browseOnly; });
        if (chosen && chosen.defaultAction) {
            defaultAction = chosen.defaultAction;
            actions[defaultAction] = chosen.actions[defaultAction];
        }
    } else if (raw.kind !== "heading") {
        if (Array.isArray(raw.actions)) {
            var definitions = raw.actions.slice(0, 12);
            var idsSeen = Object.create(null);
            definitions.forEach(function(a) {
                var id = a && text(a.id, 96);
                if (!id || id === "default" || !keyPattern.test(id)) return;
                if (idsSeen[id]) { delete actions[id]; return; }
                idsSeen[id] = true;
                var action = normalizeAction(a, registration, label);
                if (action) actions[id] = action;
            });
            var requested = text(raw.defaultAction, 96);
            if (actions[requested]) defaultAction = requested;
        } else {
            var action = normalizeAction(raw.action, registration, label);
            if (action) {
                defaultAction = "provider-action";
                actions[defaultAction] = action;
            }
        }
    }
    return {
        id: id, title: label, subtitle: text(raw.subtitle, 240), icon: text(raw.icon, 96),
        actions: actions, defaultAction: defaultAction, children: children, heading: raw.kind === "heading",
        browseOnly: raw.browseOnly === true, choose: raw.explicitSelection === true
    };
}

function normalizeAction(raw, registration, label) {
    if (!raw || !keyPattern.test(text(raw.verb, 96)) || !isGranted(registration, raw.verb)) return null;
    var target = text(raw.target, 512);
    return target ? { verb: raw.verb, target: target, label: text(raw.label, 160) || label } : null;
}

function render(node, scope, nonce, depth, choose, request) {
    var id = "provider:" + scope + ":" + node.id;
    var shown = node.children.filter(function(child) { return !child.browseOnly || request.browse; });
    var children = shown.map(function(child) { return render(child, scope, nonce, depth + 1, choose || !node.defaultAction, request); });
    var actions = Object.keys(node.actions).map(function(id) {
        return { id: id, label: node.actions[id].label, default: id === node.defaultAction };
    });
    var selectable = actions.length > 0;
    return {
        id: "row:" + id, nodeId: id, title: node.title, label: node.title, subtitle: node.subtitle,
        source: "provider:" + scope, backendId: "provider:" + scope,
        kind: children.length ? "group" : node.heading ? "status" : "backend-result",
        icon: node.icon || "folder-symbolic", depth: depth, selectable: selectable,
        actions: actions, children: children, hasAction: selectable, canExecuteNow: selectable,
        executable: selectable, expandable: children.length > 0, alwaysExpanded: children.length > 0,
        ownVisible: selectable,
        placement: depth > 0 ? "group-child" : children.length ? "nested-group" : "standalone", display: { showSubtitle: !!node.subtitle },
        metadata: { providerNonce: nonce, explicitSelection: choose || node.choose || !node.defaultAction, recordUsage: false },
        recipes: { activate: node.defaultAction ? [["run-action", { action: node.defaultAction }]] : [["noop"]] }
    };
}

function search(route, nonce, response, maxRows) {
    var registration = route.registration;
    var provider = registration && registration.provider;
    var candidates = [];
    var error = "";
    var incomplete = false;
    if (!provider || !registration.enabled) error = "provider-unavailable";
    else {
        try {
            var results = response ? response.nodes
                : typeof provider.search === "function" ? provider.search(route.request) : provider.nodes;
            if (response && response.error) error = "provider-failed";
            if (!Array.isArray(results)) error = "invalid-provider-response";
            else {
                var ids = Object.create(null), budget = { remaining: 120 };
                var limit = Math.min(results.length, 2048);
                incomplete = results.length > limit;
                var ranked = [];
                for (var i = 0; i < limit; ++i) {
                    var raw = results[i];
                    if (!raw || typeof raw !== "object" || (raw.browseOnly === true && !route.request.browse)) continue;
                    var id = text(raw.id, 512), label = text(raw.title, 160);
                    if (!label || !nodeKeyPattern.test(id)) continue;
                    var evidence = raw.evidence === undefined ? fieldEvidence(route.request.tokens, label) : raw.evidence;
                    var order = evidenceOrder(evidence, route.request.tokens.length);
                    if (order || !route.request.tokens.length) ranked.push({ raw: raw, id: id, order: order });
                }
                ranked.sort(function(a, b) { return b.order - a.order || (a.id === b.id ? 0 : a.id < b.id ? -1 : 1); });
                for (var j = 0; j < ranked.length && budget.remaining > 0; ++j) {
                    var candidate = ranked[j];
                    var n = normalizeNode(candidate.raw, registration, ids, budget, 0);
                    if (n) candidates.push({ node: n, order: candidate.order });
                }
                incomplete = incomplete || budget.remaining <= 0;
            }
        } catch (_) { error = "provider-failed"; }
    }
    if (error) candidates = [];
    var best = candidates.length ? candidates[0].order : 0;
    var choices = candidates.filter(function(c) { return c.order === best; }).length;
    var actions = Object.create(null);
    function collect(node) {
        if (Object.keys(node.actions).length)
            actions["provider:" + route.scope + ":" + node.id] = node.actions;
        node.children.forEach(function(child) {
            if (!child.browseOnly || route.request.browse) collect(child);
        });
    }
    var rows = candidates.slice(0, maxRows === undefined ? 12 : Math.max(0, maxRows)).map(function(entry, i) {
        collect(entry.node);
        return render(entry.node, route.scope, nonce, 0, incomplete || i !== 0 || choices !== 1 || best < 2, route.request);
    });
    return { rows: rows, actions: actions, scope: route.scope, nonce: nonce,
        registration: registration, error: error, incomplete: incomplete };
}

function dispatch(snapshot, currentRegistrations, nodeId, nonce, actionId) {
    if (!snapshot || snapshot.nonce !== nonce || !keyPattern.test(text(actionId, 96))) return false;
    var reg = snapshot.registration;
    if (!reg || !reg.enabled || (currentRegistrations || []).indexOf(reg) === -1) return false;
    var live = matchScope(currentRegistrations, [], snapshot.scope);
    if (!live || live.registration !== reg) return false;
    var action = snapshot.actions[nodeId] && snapshot.actions[nodeId][actionId];
    if (!action || !isGranted(reg, action.verb)) return false;
    return reg.handlers[action.verb](action.target) === true;
}

if (typeof module !== "undefined") module.exports = { matchScope: matchScope, search: search,
    dispatch: dispatch, fieldEvidence: fieldEvidence, evidenceOrder: evidenceOrder };
