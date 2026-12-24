// Both the synchronous builder and the desktop worker use the same insertion
// order. Candidate limits make the order within each bucket significant.
export function empty() {
    return {
        exact: Object.create(null), prefix: Object.create(null), byInitial: Object.create(null),
        acronym: Object.create(null), acronymPrefix: Object.create(null),
        terms: Object.create(null), termsByLength: Object.create(null)
    };
}

// Strip alignment offsets and QML references before crossing the worker boundary.
export function terms(field) {
    return {
        words: field.words.map(word => word.norm),
        acronym: field.acronymLetters.map(letter => letter.char).join(""),
        joined: field.alignment?.joined || "",
        starts: field.alignment?.words.map(word => word.start) || []
    };
}

function addTerm(index, term, node) {
    if (!index.terms[term]) {
        const length = term.length;
        if (!index.termsByLength[length]) index.termsByLength[length] = [];
        index.termsByLength[length].push(term);
    }
    addIndexEntry(index.terms, term, node);
}

function addIndexEntry(map, key, nd) {
    if (!key) return;
    if (!map[key]) map[key] = [];
    // Nodes are added in order and all fields of a node are contiguous.
    const bucket = map[key];
    if (bucket[bucket.length - 1] !== nd) bucket.push(nd);
}

export function addField(idx, field, nd) {
    for (const word of field.words) {
        if (!word) continue;
        addIndexEntry(idx.exact, word, nd);
        addTerm(idx, word, nd);
        for (let pi = 1; pi <= word.length; pi += 1)
            addIndexEntry(idx.prefix, word.slice(0, pi), nd);
    }
    if (field.joined.length >= 2) {
        const key = field.joined;
        addIndexEntry(idx.exact, key, nd);
        addTerm(idx, key, nd);
        for (let n = 2; n <= key.length; ++n)
            addIndexEntry(idx.prefix, key.slice(0, n), nd);
        // A span can begin within a label. Its first two letters
        // can come from the same word or from two word initials.
        const boundaries = field.starts;
        const limit = Math.min(12, boundaries.length);
        for (let b = 0; b + 1 < limit; ++b) {
            const start = boundaries[b];
            addIndexEntry(idx.byInitial, key.slice(start, start + 2), nd);
            for (let j = b + 1; j < limit; ++j)
                addIndexEntry(idx.byInitial, key[start] + key[boundaries[j]], nd);
        }
    }
    const acronym = field.acronym;
    if (acronym.length >= 2) {
        addIndexEntry(idx.acronym, acronym, nd);
        for (let api = 2; api <= acronym.length; api += 1)
            addIndexEntry(idx.acronymPrefix, acronym.slice(0, api), nd);
    }
}
