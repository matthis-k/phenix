function address(text) {
    // Don't auto-open other schemes, raw credentials, controls, or whitespace.
    const hostPart = "(?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\\.)+[a-z]{2,63}";
    const accepted = new RegExp("^(https?://)?(" + hostPart + ")(?::([0-9]{1,5}))?(?:[/?#][^\\s\\\\<>\u0000-\u001f]*)?$", "i").exec(text);
    if (!accepted || accepted[2].length > 253 || (accepted[3] && (Number(accepted[3]) < 1 || Number(accepted[3]) > 65535)))
        return "";
    return accepted[1] ? text : "https://" + text;
}

function interpret(raw, explicitScope) {
    const text = String(raw || "").trim();
    if (!text) return null;
    if (explicitScope) return { mode: "search", query: text };
    if (/^(?:[/~]|file:|@files?(?:\s|$))/i.test(text)) return null;
    const cue = /^web\s+(\S.*)$/i.exec(text);
    if (cue) return { mode: "explicit-web", query: cue[1] };
    const url = address(text);
    return url ? { mode: "address", query: text, url } : { mode: "search", query: text };
}

function launchUrl(intent) {
    if (!intent || !intent.query) return "";
    if (intent.mode === "address") return address(intent.query);
    return "https://duckduckgo.com/?q=" + encodeURIComponent(intent.query);
}

if (typeof module !== "undefined") module.exports = { interpret, address, launchUrl };
