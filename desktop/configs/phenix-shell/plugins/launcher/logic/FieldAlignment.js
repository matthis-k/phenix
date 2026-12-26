.pragma library

// A field keeps its original UTF-16 offsets for QML highlighting. Only
// separators between words are soft. Keep punctuation such as +, # and /.
function key(text) {
    return text.normalize("NFKD").replace(/[\u0300-\u036f]/g, "").replace(/(\S)[\s_-]+(?=[^\s_-])/g, "$1");
}

function queryKey(query) {
    if (/[:/\\|,;]/.test(query.raw || "")) return "";
    return key(query.tokens.map(token => token.normalized).join(" "));
}

// Consecutive copies of a word share one run. Preserve original indexes
// so surplus copies never claim an already highlighted occurrence.
function runs(terms) {
    const groups = [];
    for (let i = 0; i < terms.length; ++i) {
        const last = groups[groups.length - 1];
        if (last && last.term === terms[i]) last.count++;
        else groups.push({ term: terms[i], start: i, count: 1 });
    }
    return groups;
}

// Compare the same sequence of terms in either direction. Count each
// distinct occurrence once. Extra context outside the matched span (e.g.
// "Browser" after repeated "Zen") is irrelevant to repetition quality.
function repetition(view, queryRuns) {
    if (!view || !queryRuns.length || !view.groups) return null;
    const groups = view.groups;
    if (!view.repeated && !queryRuns.some(group => group.count > 1)) return null;
    let best = null;
    for (let start = 0; start + queryRuns.length <= groups.length; ++start) {
        let matched = 0, total = 0, repeated = false;
        const tokenIndexes = [], highlights = [];
        for (let j = 0; j < queryRuns.length; ++j) {
            const query = queryRuns[j], field = groups[start + j];
            if (query.term !== field.term) break;
            const shared = Math.min(query.count, field.count);
            const copies = Math.max(query.count, field.count);
            if (copies > 1) repeated = true;
            matched += query.term.length * shared;
            total += query.term.length * copies;
            for (let k = 0; k < shared; ++k) {
                tokenIndexes.push(query.start + k);
                const word = view.words[field.start + k];
                highlights.push({ start: view.offsets[word.start], end: view.ends[word.end - 1], kind: "exact" });
            }
            if (j === queryRuns.length - 1 && repeated && (!best || matched / total > best.ratio))
                best = { ratio: matched / total, tokenIndexes, highlights, start };
        }
    }
    return best;
}

function prepare(text) {
    const words = [], offsets = [], ends = [];
    let joined = "";
    const parts = /[^\s_-]+/g;
    let match;
    while ((match = parts.exec(text)) !== null) {
        const start = joined.length;
        let offset = match.index;
        for (const ch of Array.from(match[0])) {
            const folded = ch.normalize("NFKD").replace(/[\u0300-\u036f]/g, "").toLowerCase();
            for (let i = 0; i < folded.length; ++i) {
                offsets.push(offset);
                ends.push(offset + ch.length);
            }
            if (!folded && joined.length > start) ends[ends.length - 1] = offset + ch.length;
            joined += folded;
            offset += ch.length;
        }
        if (joined.length > start) words.push({ start, end: joined.length });
    }
    if (!words.length || /^[-_]|[-_]$/.test(text.trim())) return null;
    const groups = runs(words.map(word => joined.slice(word.start, word.end)));
    return { joined, words, offsets, ends, groups, repeated: groups.length < words.length };
}

function ranges(view, start, end, kind) {
    const out = [];
    for (const word of view.words) {
        if (word.start >= end) break;
        if (word.end <= start) continue;
        out.push({ start: view.offsets[Math.max(start, word.start)],
            end: view.ends[Math.min(end, word.end) - 1], kind });
    }
    return out;
}

// At each word boundary retain the cheapest path to each query offset.
// Taking only a prefix of each word prevents reuse of a character. A skipped
// word costs more than skipping the same number of letters within a word.
function prefixes(view, query) {
    if (!view || view.words.length < 2 || query.length < 3 || query.length > 64
            || query.length > view.joined.length || view.joined[0] !== query[0]) return null;
    let states = [{ cost: 0, ranges: [] }];
    let best = null;
    for (let wi = 0; wi < Math.min(view.words.length, 12); ++wi) {
        const word = view.words[wi], length = word.end - word.start;
        const next = [];
        for (let at = 0; at < states.length; ++at) {
            const path = states[at];
            if (!path) continue;
            for (let n = 0; n <= length; ++n) {
                if (n && view.joined[word.start + n - 1] !== query[at + n - 1]) break;
                if (!n && !wi) continue;
                const done = at + n === query.length;
                const cost = path.cost + (done ? 0 : length - n + (n ? 0 : 4));
                const old = done ? best : next[at + n];
                if (!old || cost < old.cost) {
                    const hits = n ? path.ranges.concat([{ start: view.offsets[word.start],
                        end: view.ends[word.start + n - 1], kind: "fuzzy" }]) : path.ranges;
                    const candidate = { cost, ranges: hits };
                    if (done) best = candidate;
                    else next[at + n] = candidate;
                }
                if (done) break;
            }
        }
        states = next;
    }
    if (!best || best.cost > query.length * 2) return null;
    best.score = 0.56 - 0.08 * best.cost / query.length;
    return best;
}

// One insertion, deletion, substitution or adjacent transposition in a word.
// Reject short spelling guesses and compare code points, not UTF-16 halves.
function oneEdit(a, b) {
    if (a === b || Math.min(a.length, b.length) < 4 || Math.abs(a.length - b.length) > 2) return false;
    const x = Array.from(a), y = Array.from(b);
    if (Math.min(x.length, y.length) < 4 || Math.max(x.length, y.length) < 5
            || Math.abs(x.length - y.length) > 1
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

// Keep original query indexes so unmatched context and action arguments
// survive alignment. A child query has its own token list and window cache.
function windows(query) {
    if (!query.tokens.length || query.tokens.length > 12 || /[:/\\|,;]/.test(query.raw || "")) return [];
    if (query.spanWindows) return query.spanWindows;
    const out = [], parts = query.tokens.map(token => key(token.normalized));
    for (let first = 0; first < parts.length; ++first) {
        let term = "";
        for (let last = first; last < parts.length; ++last) {
            term += parts[last];
            if (term.length > 64) break;
            if (term.length >= 3) out.push({ first, last, term });
        }
    }
    query.spanWindows = out;
    return out;
}

// Start at any word boundary. Offsets and ends still point into the
// original label, even when matching only a suffix of the field.
function localHits(view, query, ids) {
    const out = [], words = view.words;
    for (const window of windows(query)) {
        const part = window.term;
        for (let b = 0; b < Math.min(12, words.length); ++b) {
            const start = words[b].start, end = start + part.length;
            if (view.joined[start] !== part[0]) continue;
            if (view.joined.startsWith(part, start)) {
                if (window.first === window.last && end <= words[b].end) continue;
                let last = b;
                while (words[last].end < end) ++last;
                const exact = words[last].end === end;
                const kind = exact ? "exact" : "prefix";
                if (ids.includes(kind))
                    out.push({ window, kind, score: exact ? 0.96 : 0.75 + 0.18 * part.length / (words[last].end - start),
                        hits: ranges(view, start, end, kind) });
                continue;
            }
            if (!ids.includes("fuzzy") || b + 1 >= words.length) continue;
            const sub = {
                joined: view.joined.slice(start), offsets: view.offsets.slice(start), ends: view.ends.slice(start),
                words: words.slice(b, b + 12).map(x => ({ start: x.start - start, end: x.end - start }))
            };
            const hit = prefixes(sub, part);
            if (hit && hit.ranges.length > 1)
                out.push({ window, kind: "fuzzy", score: hit.score * 0.55, hits: hit.ranges });
            for (const word of sub.words.slice(1)) {
                if (word.end > part.length + 1) break;
                if (word.end >= part.length - 1 && oneEdit(part, sub.joined.slice(0, word.end)))
                    out.push({ window, kind: "fuzzy", score: 0.33, hits: ranges(view, start, start + word.end, "fuzzy") });
            }
        }
    }
    return out;
}

// Longest weighted chain in both query order and original field offsets.
// Character weights are local to this selection. Global ranking retains
// its existing query token coverage and penalties.
function select(query, evidence) {
    const hits = evidence.map(item => {
        const indexes = item.tokenIndexes;
        return { item, first: indexes[0], last: indexes[indexes.length - 1],
            begin: item.ranges[0].start, end: item.ranges[item.ranges.length - 1].end,
            length: indexes.reduce((sum, i) => sum + query.tokens[i].normalized.length, 0) };
    }).sort((a, b) => a.first - b.first || b.last - a.last);
    let winner = null;
    for (let n = 0; n < hits.length; ++n) {
        const hit = hits[n];
        let previous = null;
        for (let m = 0; m < n; ++m) {
            const p = hits[m];
            if (p.last < hit.first && p.end <= hit.begin && (!previous || p.value > previous.value))
                previous = p;
        }
        hit.previous = previous;
        // Prefer initials plus a word over a spelling guess on that word alone.
        const bonus = hit.item.strategy === "fuzzy" && hit.item.ranges.length > 1 ? 0.15 : 0;
        hit.value = (previous ? previous.value : 0) + hit.length * (1 + hit.item.effective + bonus);
        if (!winner || hit.value > winner.value) winner = hit;
    }
    const selected = [];
    for (let hit = winner; hit; hit = hit.previous) selected.unshift(hit.item);
    return selected;
}
