.pragma library
.import "FieldAlignment.js" as Alignment

function normalize(value) {
    return String(value || "").trim().toLowerCase().replace(/[-_\s]+/g, " ");
}

function phrase(term, label, action) {
    if (!term || !label) return 0;
    if (term === label) return 3;
    if (action && term.length >= 3 && !term.includes(" ")) {
        const joined = Alignment.key(label);
        if (joined === term) return 3;
        if (joined.startsWith(term)) return 2;
    }
    const tokens = term.split(" "), words = label.split(" ");
    let best = 0;
    for (let start = 0; start + tokens.length <= words.length && (action || start === 0); ++start) {
        let typo = false, matched = true;
        for (let i = 0; i < tokens.length; ++i) {
            const t = tokens[i], w = words[start + i];
            if (t === w || (t.length >= 2 && w.startsWith(t))) continue;
            if (!typo && Alignment.oneEdit(t, w)) typo = true;
            else { matched = false; break; }
        }
        if (matched && (!typo || action || tokens.length === words.length))
            best = Math.max(best, typo ? 1 : 2);
    }
    return best;
}

function index(apps) {
    return apps.map(app => ({
        app, title: normalize(app.title), role: normalize(app.genericName),
        titleView: Alignment.prepare(app.title || ""),
        roleView: Alignment.prepare(app.genericName || ""),
        actions: (app.children || []).map(action => ({
            action,
            labels: Array.from(new Set([action.title].concat(action.aliases || []).map(normalize)))
        }))
    }));
}

// A literal title wins collisions such as "ZenBrowser" vs "Zen Browser".
// Preserve ties at each strength so the provider can require selection.
function owners(entries, terms, allowAbbreviation) {
    const key = Alignment.key(terms);
    const canJoin = key.length >= 3 && !/[:/\\|,;]/.test(terms);
    let strength = 0;
    const matches = [];
    for (const entry of entries) {
        const title = entry.titleView, role = entry.roleView;
        let rank = 0;
        if (entry.title === terms) rank = 6;
        else if (canJoin && title && title.joined === key) rank = 5;
        else if (entry.role === terms || (canJoin && role && role.joined === key)) rank = 4;
        else if (allowAbbreviation && canJoin) {
            if ((title && title.joined.startsWith(key)) || (role && role.joined.startsWith(key)))
                rank = 2;
            else
                rank = Math.min(Math.max(phrase(terms, entry.title, false), phrase(terms, entry.role, false)), 2);
            if (!rank && title && title.words.length > 1 && Alignment.oneEdit(key, title.joined))
                rank = 1;
        }
        if (!rank || rank < strength) continue;
        if (rank > strength) { matches.length = 0; strength = rank; }
        matches.push(entry);
    }
    // Both title forms confer the same ownership for action resolution.
    return { matches, strength: Math.min(strength, 5) };
}

function suggestions(entries, terms) {
    const key = Alignment.key(terms);
    if (key.length < 3 || /[:/\\|,;]/.test(terms)) return null;
    const hits = [];
    for (const entry of entries) {
        const match = Alignment.prefixes(entry.titleView, key);
        if (match) hits.push(Object.assign({}, entry, { suggestionScore: match.score }));
    }
    if (!hits.length) return null;
    hits.sort((a, b) => b.suggestionScore - a.suggestionScore);
    return { mode: "suggestion", entries: hits };
}

// Keep literal owners and qualified actions ahead of repeated-word
// suggestions. Unequal counts cannot authorize a launch on their own.
function repeatedOwners(entries, terms, full, browsing) {
    if (/[:/\\|,;]/.test(terms)) return null;
    const groups = Alignment.runs(terms.split(" "));
    const repeated = groups.some(group => group.count > 1);
    const candidates = full.strength === 2 ? full.matches : entries;
    if (!repeated && !full.strength) return null;
    const hits = [];
    let adjusted = false;
    for (const entry of candidates) {
        const match = Alignment.repetition(entry.titleView, groups);
        if (!match || match.start !== 0) {
            if (full.strength === 2) hits.push(entry);
            continue;
        }
        adjusted = true;
        hits.push(Object.assign({}, entry, { suggestionScore: 0.99 * match.ratio }));
    }
    if (!adjusted) return null;
    const uncertain = hits.some(hit => hit.suggestionScore < 0.99);
    return { mode: uncertain ? "suggestion" : "apps", entries: hits, browse: browsing };
}

function resolve(entries, raw, browsing) {
    const terms = normalize(raw);
    if (!terms) return null;
    const full = owners(entries, terms, true);
    if (full.strength >= 4)
        return { mode: "apps", entries: full.matches, browse: browsing, exactName: full.strength === 5 };

    // "open" is an app intent only if the residual name/role resolves.
    // Unknown text stays intact for the caller's ordinary fallback.
    if (terms.startsWith("open ") || terms.startsWith("web ")) {
        const requested = owners(entries, terms.slice(terms.indexOf(" ") + 1), false);
        if (requested.strength >= 4)
            return { mode: "apps", entries: requested.matches, browse: browsing,
                exactName: requested.strength === 5 };
    }

    let split = terms.indexOf(" "), known = null, best = null;
    for (; split >= 0; split = terms.indexOf(" ", split + 1)) {
        const owner = owners(entries, terms.slice(0, split), true);
        if (!owner.strength) continue;
        const subject = terms.slice(split + 1);
        if (owner.strength >= 4 && (!known || owner.strength >= known.strength))
            known = { matches: owner.matches, strength: owner.strength, split };
        const hits = [];
        for (const entry of owner.matches) {
            for (const option of entry.actions) {
                const rank = Math.max(...option.labels.map(label => phrase(subject, label, true)));
                if (rank) hits.push({ entry, action: option.action, rank });
            }
        }
        if (!hits.length) continue;
        const literal = hits.some(hit => hit.rank >= 2);
        const qualified = { mode: "actions", matches: hits.filter(hit => !literal || hit.rank >= 2), strength: owner.strength, split };
        if (!best || owner.strength >= best.strength) best = qualified;
    }
    // A longer verified app name cannot accidentally borrow a shorter app's action.
    if (best && (!known || best.strength > known.strength
            || (best.strength === known.strength && best.split >= known.split)))
        return best;
    const repeated = repeatedOwners(entries, terms, full, browsing);
    if (repeated) return repeated;
    if (full.strength === 2)
        return { mode: "apps", entries: full.matches, browse: browsing };
    if (known)
        return { mode: "companion", entries: known.matches };
    if (full.strength === 1)
        return { mode: "typo", entries: full.matches };
    return suggestions(entries, terms);
}
