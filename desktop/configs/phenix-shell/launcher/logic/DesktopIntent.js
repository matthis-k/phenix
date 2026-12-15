.pragma library

function normalize(value) {
    return String(value || "").trim().toLowerCase().replace(/[-_\s]+/g, " ");
}

// One insertion, deletion, substitution or adjacent transposition in a word.
// Reject short spelling guesses and compare code points, not UTF-16 halves.
function oneEdit(a, b) {
    const x = Array.from(a), y = Array.from(b);
    if (Math.min(x.length, y.length) < 4 || Math.max(x.length, y.length) < 5
            || Math.abs(x.length - y.length) > 1 || a === b
            || !x.concat(y).every(c => c.toLowerCase() !== c.toUpperCase()))
        return false;
    let i = 0;
    while (i < x.length && x[i] === y[i]) ++i;
    if (x.length !== y.length)
        return x.slice(i + (x.length > y.length ? 1 : 0)).join("")
            === y.slice(i + (y.length > x.length ? 1 : 0)).join("");
    return x.slice(i + 1).join("") === y.slice(i + 1).join("")
        || (x[i] === y[i + 1] && x[i + 1] === y[i] && x.slice(i + 2).join("") === y.slice(i + 2).join(""));
}

function phrase(term, label, action) {
    if (!term || !label) return 0;
    if (term === label) return 3;
    const tokens = term.split(" "), words = label.split(" ");
    let best = 0;
    for (let start = 0; start + tokens.length <= words.length && (action || start === 0); ++start) {
        let typo = false, matched = true;
        for (let i = 0; i < tokens.length; ++i) {
            const t = tokens[i], w = words[start + i];
            if (t === w || (t.length >= 2 && w.startsWith(t))) continue;
            if (!typo && oneEdit(t, w)) typo = true;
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
        actions: (app.children || []).map(action => ({
            action,
            labels: Array.from(new Set([action.title].concat(action.aliases || []).map(normalize)))
        }))
    }));
}

function owners(entries, terms, allowAbbreviation) {
    let strength = 0;
    const matches = [];
    for (const entry of entries) {
        const rank = entry.title === terms ? 5 : entry.role && entry.role === terms ? 4
            : !allowAbbreviation || Array.from(terms.replace(/ /g, "")).length < 3 ? 0
            : Math.min(Math.max(phrase(terms, entry.title, false), phrase(terms, entry.role, false)), 2);
        if (!rank || rank < strength) continue;
        if (rank > strength) { matches.length = 0; strength = rank; }
        matches.push(entry);
    }
    return { matches, strength };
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
    if (full.strength === 2)
        return { mode: "apps", entries: full.matches, browse: browsing };
    if (known)
        return { mode: "companion", entries: known.matches };
    if (full.strength === 1)
        return { mode: "typo", entries: full.matches };
    return null;
}
