.pragma library
.import "../../../utils/QueryPathRanking.js" as QueryPaths

// Keep the namespace distinct from global search. Router trimming is
// independent of the raw-query classification: trailing space is intent.
var wifiPrefix = "^\\s*:?\\s*[Ww][Ii]-?[Ff][Ii]";
var routePattern = wifiPrefix + "(?:\\s+|$)(.*)$";
var connectRoutePattern = wifiPrefix + "\\s+[Cc][Oo][Nn][Nn][Ee][Cc][Tt](?:\\s+|$)(.*)$";

// The same vocabulary drives both the legacy Networking tree and Wi-Fi
// scope. Never infer additional action synonyms from SSID matches.
var actions = {
    toggle: ["toggle", "switch"],
    on: ["on", "enable", "start"],
    off: ["off", "disable", "stop"],
    connect: ["connect"],
    settings: ["settings"]
};

function actionAliases(id) {
    return (actions[id] || []).slice();
}

function normalized(text) {
    return String(text || "").trim().replace(/\s+/g, " ").toLowerCase();
}

function matchingActions(filter) {
    var ids = Object.keys(actions);
    var displayNames = { on: "turn on", off: "turn off", toggle: "toggle wi-fi" };
    function names(id) {
        return displayNames[id] ? actions[id].concat(displayNames[id]) : actions[id];
    }
    var exact = ids.filter(function(id) { return names(id).indexOf(filter) >= 0; });
    if (exact.length)
        return exact;
    // Keep an incomplete but recognizable command ahead of SSIDs. Match
    // the whole residual, not the first word of a multiword network name.
    return filter.length < 2 ? [] : ids.filter(function(id) {
        return names(id).some(function(alias) { return alias.startsWith(filter); });
    });
}

function parse(raw) {
    var text = String(raw || "");
    var prefix = new RegExp(wifiPrefix + "(?=\\s|$)").exec(text);
    if (!prefix)
        return null;
    var residual = text.slice(prefix[0].length);
    if (!residual)
        return { kind: "toggle" };
    var filter = normalized(residual);
    if (!filter)
        return { kind: "actions", ids: ["connect", "settings", "toggle", "on", "off"] };
    var explicitConnect = /^connect(?: |$)/.exec(filter);
    if (explicitConnect)
        return { kind: "networks", filter: filter.slice(explicitConnect[0].length), implicit: false };
    var matches = matchingActions(filter);
    if (matches.length === 1 && matches[0] === "connect")
        return { kind: "networks", filter: "", implicit: false };
    if (matches.length)
        return { kind: "actions", ids: matches };
    const split = filter.indexOf(" ");
    const headMatches = split < 0 ? [] : matchingActions(filter.slice(0, split));
    if (headMatches.length === 1 && headMatches[0] === "connect")
        return { kind: "networks", filter: filter, alternateFilter: filter.slice(split + 1), implicit: true };
    return { kind: "networks", filter: filter, implicit: true };
}

function key(item) {
    return JSON.stringify([item.ssid, item.security || ""]);
}

function results(networks, filter) {
    var best = new Map();
    for (var item of networks || []) {
        if (!item || !item.id || !normalized(item.ssid) || normalized(item.ssid).indexOf(filter) < 0)
            continue;
        var identity = key(item);
        var prior = best.get(identity);
        if (!prior || (item.connected && !prior.connected)
                || (Boolean(item.connected) === Boolean(prior.connected)
                    && Number(item.signalStrength || 0) > Number(prior.signalStrength || 0)))
            best.set(identity, item);
    }
    return Array.from(best.values()).sort(function(a, b) {
        return Number(!!b.connected) - Number(!!a.connected)
            || Number(normalized(b.ssid).startsWith(filter)) - Number(normalized(a.ssid).startsWith(filter))
            || String(a.ssid).localeCompare(String(b.ssid))
            || String(a.security || "").localeCompare(String(b.security || ""));
    });
}

// Consuming the Connect prefix and forwarding it are competing paths, not
// two opportunities for the same token to contribute to one result.
var defaultPathPolicy = {
    abbreviatedStep: 0.02,
    skippedStep: 0.18,
    prefix: 0.06,
    contains: 0.20
};

function resolveNetworkResults(networks, intent, policy) {
    const p = Object.assign({}, defaultPathPolicy, policy || {});
    const paths = QueryPaths.optionalStepPaths("connect", intent.filter, intent.alternateFilter, intent.implicit, p);
    const matches = QueryPaths.rank(paths, filter => results(networks, filter), key, (item, filter) => {
        if (paths.length === 1 || !filter)
            return 0; // Uncontested lists retain connected-first/native result order.
        const title = normalized(item.ssid);
        return title === filter ? 0 : title.startsWith(filter) ? p.prefix : p.contains;
    });
    return { matches, penalty: matches.length ? matches[0].penalty : paths[0].penalty };
}
