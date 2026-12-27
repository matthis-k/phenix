function exactTerm(term) {
    // Match a single app title token without relying on QML's Unicode regex
    // property escapes (not available on all supported QV4 runtimes).
    if (term.length < 3 || term.length > 63 || /\s/.test(term)) return false;
    return Array.from(term).every((c, i) => /^[a-z0-9]$/i.test(c)
        || (i > 0 && (c === "_" || c === "-")) || c.codePointAt(0) > 127);
}

function expand(path, home) {
    return path === "~" ? home : path.startsWith("~/") ? home + path.slice(1) : path;
}

function request(raw, home, exactAppNames) {
    let text = String(raw || "").trim();
    if (!text || /[\u0000-\u001f]/.test(text)) return null;
    const scoped = /^@files?(?:\s+|$)/i.exec(text);
    if (scoped) text = text.slice(scoped[0].length).trim();
    const anchored = /^(?:"((?:~\/|\/)[^"]+)"|((?:~\/|\/)\S+))\s+(\S.*)$/.exec(text);
    // A file name holds no slash: "~/My Documents/plan" is a path to browse.
    if (anchored && !anchored[3].includes("/")) return { mode: "directory", folder: expand(anchored[1] || anchored[2], home), term: anchored[3] };
    if (scoped && text && !text.startsWith("/") && !text.startsWith("~"))
        return { mode: "scoped", folder: home, term: text };
    if (!scoped && exactTerm(text) && (exactAppNames || []).includes(text.toLowerCase()))
        return { mode: "exact", folder: home, term: text };
    return null;
}

// A path to browse lists its last folder and filters it by what follows. The
// typed folder is kept, so that going deeper extends what the user wrote.
function browse(raw, home) {
    const text = String(raw || "").trim();
    const typed = /^(?:@files?\s+)?(~?\/(?:.*\/)?)([^/]*)$/i.exec(text);
    if (!typed || /[\u0000-\u001f]/.test(text)) return null;
    return { typed: text.slice(0, text.length - typed[2].length), folder: expand(typed[1], home), filter: typed[2] };
}

function command(intent, max) {
    if (!intent || !intent.folder?.startsWith("/") || !intent.term) return [];
    const common = ["fd", "--absolute-path", "--max-results", String(max), "--type", "f", "--ignore-case", "--print0"];
    if (intent.mode === "exact")
        return common.concat(["--regex", "--", "^" + intent.term.replace(/[.*+?^${}()|[\]\\]/g, "\\$&") + "(?:\\.[^/]+)?$", intent.folder]);
    return common.concat(["--fixed-strings", "--", intent.term, intent.folder]);
}

function exactFilename(path, term) {
    const name = path.split("/").pop().toLowerCase();
    const wanted = term.toLowerCase();
    return name === wanted || name.startsWith(wanted + ".");
}

if (typeof module !== "undefined") module.exports = { request, browse, command, exactFilename };
