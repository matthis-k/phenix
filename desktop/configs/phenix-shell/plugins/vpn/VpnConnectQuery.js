.pragma library
.import "../../utils/QueryPathRanking.js" as QueryPaths

var defaultPathPolicy = {
    abbreviatedStep: 0.02,
    skippedStep: 0.10,
    prefix: 0.02,
    contains: 0.05
};

function normalized(value) {
    return String(value || "").trim().replace(/\s+/g, " ").toLowerCase();
}

function parse(raw) {
    const match = /^\s*:?\s*vpn(?=$|\s)(.*)$/i.exec(raw || "");
    if (!match || match[1] === "")
        return null; // Existing bare switch owns it.
    const term = normalized(match[1]);
    if (["off", "disconnect", "stop", "toggle", "switch", "on", "enable", "start"].includes(term))
        return null; // Existing explicit switch actions.
    if (term === "settings")
        return { kind: "settings" };
    if (!term)
        return { kind: "browse", filter: "", implicit: false };
    function bareConnect() {
        return { kind: /\s$/.test(raw) ? "connect-browse" : "connect-default", filter: "", implicit: false };
    }
    if (term === "connect")
        return bareConnect();
    if (term.startsWith("connect "))
        return { kind: "destinations", filter: term.slice("connect ".length), implicit: false };
    const tokens = term.split(" ");
    if (tokens[0].length >= 2 && "connect".startsWith(tokens[0])) {
        if (tokens.length === 1)
            return bareConnect();
        return { kind: "destinations", filter: term, alternateFilter: tokens.slice(1).join(" "), implicit: true };
    }
    return { kind: "destinations", filter: term, implicit: true };
}

function resolve(destinations, intent, policy) {
    const p = Object.assign({}, defaultPathPolicy, policy || {});
    const paths = QueryPaths.optionalStepPaths("connect", intent.filter, intent.alternateFilter, intent.implicit, p);
    const entries = [{ id: "default", value: "default", kind: "default", terms: ["default"] }];
    for (const item of destinations || []) {
        const value = item.kind === "fastest" ? "fastest" : item.value;
        const name = String(item.label || item.name || value || "");
        if (!value || !name || item.id === "default")
            continue;
        entries.push({ id: String(item.id || value), value, name, kind: item.kind, subtext: item.subtext,
            terms: [name, item.name, value].filter(Boolean).map(normalized) });
    }
    function any(entry, filter, prefix) {
        return entry.terms.some(term => prefix ? term.startsWith(filter) : term.includes(filter));
    }
    function quality(entry, filter) {
        return !filter || entry.terms.includes(filter) ? 0
            : any(entry, filter, true) ? p.prefix : p.contains;
    }
    function matches(filter) {
        return entries.filter(entry => any(entry, filter, entry.kind === "default")).sort((a, b) =>
            Number(b.kind === "default") - Number(a.kind === "default")
            || quality(a, filter) - quality(b, filter)
            || Number(b.kind === "fastest") - Number(a.kind === "fastest")
            || String(a.name || "").localeCompare(String(b.name || "")));
    }
    const ranked = QueryPaths.rank(paths, matches, entry => entry.id, quality);
    return { ranked, pathPenalty: ranked.length ? ranked[0].penalty : paths[0].penalty };
}
