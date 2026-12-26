.pragma library
.import "../../../utils/QueryPathRanking.js" as QueryPaths

var defaultPathPolicy = {
    abbreviatedStep: 0.02,
    skippedStep: 0.10,
    prefix: 0.07,
    contains: 0.24,
    nearMatch: 0.10
};

function normalized(value) {
    return String(value || "").trim().replace(/\s+/g, " ").toLowerCase();
}

function parse(raw) {
    const input = String(raw || "");
    const scope = /^\s*:?\s*(?:bluetooth|bt)(?=$|\s)(.*)$/i.exec(input);
    if (!scope) return null;
    const tokens = normalized(scope[1]).split(" ");
    const head = tokens[0];
    // Radio commands keep their own interpretation even with an unrelated
    // suffix. This avoids turning a typo after "off" into a device action.
    if (!head || ["settings","on","off","toggle","switch","enable","disable","start","stop"].includes(head))
        return null;
    const step = head.length >= 2 ? ["pair", "connect"].find(op => op.startsWith(head)) : null;
    if (!step) return head.length >= 2 ? { mode: "find", filter: tokens.join(" ") } : null;
    const filter = tokens.slice(1).join(" ");
    if (!filter)
        return { mode: /\s$/.test(input) ? "browse" : "command", operation: step, filter: "" };
    return { mode: "find", operation: step, filter, explicit: head === step };
}

function resolve(entries, intent, policy) {
    const p = Object.assign({}, defaultPathPolicy, policy || {});
    const kinds = intent.operation ? [intent.operation] : ["connect", "pair"];
    const hits = [];
    for (const kind of kinds) {
        const path = { kind, filter: intent.filter, penalty: intent.operation
            ? (intent.explicit || intent.mode !== "find" ? 0 : p.abbreviatedStep) : p.skippedStep };
        const candidates = entries.filter(entry => entry.operation === kind);
        hits.push(...QueryPaths.rank([path], filter => candidates.filter(entry => entry.search.includes(filter)),
            entry => entry.id, (entry, filter) => !filter || entry.search === filter ? 0
                : entry.search.startsWith(filter) ? p.prefix : p.contains));
    }
    const sorted = hits.sort((a, b) => a.penalty - b.penalty || a.item.name.localeCompare(b.item.name)
        || a.item.id.localeCompare(b.item.id));
    if (intent.mode !== "find" || !hits.length)
        return { hits: sorted, direct: false };
    const plausible = sorted.filter(hit => hit.penalty <= sorted[0].penalty + p.nearMatch + 0.000001);
    return { hits: plausible, direct: plausible.length === 1 && plausible[0].penalty <= p.skippedStep + p.prefix };
}
