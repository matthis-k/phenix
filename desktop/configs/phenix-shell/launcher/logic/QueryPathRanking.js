.pragma library

// A path supplies only the tokens left for its terminal matcher. The caller
// decides which paths are legal and assigns costs to each route and match.
function rank(paths, match, key, matchPenalty) {
    const best = new Map();
    let order = 0;
    for (const path of paths) {
        for (const item of match(path.filter)) {
            const penalty = path.penalty + matchPenalty(item, path.filter);
            const id = key(item);
            const prior = best.get(id);
            if (!prior || penalty < prior.penalty)
                best.set(id, { item, path: path.kind, penalty, order: order++ });
        }
    }
    return Array.from(best.values()).sort((a, b) => a.penalty - b.penalty || a.order - b.order);
}


// Optional intermediate step: an abbreviation can be consumed on one path
// or left for the child on another. An exact route supplies its child filter
// directly and doesn't create a competing interpretation.
function optionalStepPaths(step, filter, alternateFilter, implicit, policy) {
    const paths = [];
    if (alternateFilter !== undefined)
        paths.push({ kind: "abbreviated-" + step, filter: alternateFilter, penalty: policy.abbreviatedStep });
    paths.push({ kind: implicit ? "shortcut" : step, filter, penalty: implicit ? policy.skippedStep : 0 });
    return paths;
}
