// Display names can collide and media titles are not application identities.
function groupStreams(streams) {
    var byApp = new Map();
    for (const stream of streams || []) {
        if (!stream?.audio) continue;
        const props = stream.properties || {};
        const appId = String(props["application.id"] || "").trim();
        const binary = String(props["application.process.binary"] || "").trim();
        const appName = String(props["application.name"] || "").trim();
        const key = appId ? "id:" + appId : binary ? "binary:" + binary : "";
        if (!key) continue;
        const group = byApp.get(key) || { key, label: appName || binary || appId, names: [], streams: [] };
        for (const name of [appName, binary, appId]) {
            if (name && !group.names.includes(name)) group.names.push(name);
        }
        if (!group.streams.some(node => node.id === stream.id)) group.streams.push(stream);
        byApp.set(key, group);
    }
    return Array.from(byApp.values()).sort((a, b) => a.key < b.key ? -1 : a.key > b.key ? 1 : 0);
}

if (typeof module !== "undefined") module.exports = { groupStreams: groupStreams };
