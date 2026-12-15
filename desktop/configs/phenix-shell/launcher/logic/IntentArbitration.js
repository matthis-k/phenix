function explicitChoice(row) {
    return Object.assign({}, row, { metadata: Object.assign({}, row.metadata, { explicitSelection: true }) });
}

// Arbitrate interpretations BEFORE the outer result limit. Do not let a cap,
// an eventual tie-break, or provider iteration order authorize an action.
function choose(rows, directive, waitingForFile) {
    if (!rows || !rows.length || directive.active) return rows;
    const exactApps = rows.filter(row => row.metadata?.exactAppName);
    const exactFiles = rows.filter(row => row.metadata?.exactFileName);
    const web = rows.filter(row => row.metadata?.explicitWebIntent);
    if (web.length)
        return exactApps.length ? exactApps.concat(web).map(explicitChoice) : web;
    const address = rows.filter(row => row.metadata?.openAddress);
    if (address.length)
        return exactApps.length ? exactApps.concat(address).map(explicitChoice) : address;
    if (exactApps.length && (exactFiles.length || waitingForFile))
        return exactApps.concat(exactFiles).map(explicitChoice);
    if (rows.some(row => row.metadata?.exactNavigation || row.metadata?.exactSystemIntent))
        return rows.filter(row => row.metadata?.exactNavigation || row.metadata?.exactSystemIntent || row.metadata?.exactAppName);
    if (!rows.some(row => row.source !== "web" && !row.metadata?.fallbackCompanion))
        return rows;
    return rows.filter(row => row.source !== "web" && !row.metadata?.fallbackCompanion);
}

if (typeof module !== "undefined") module.exports = { choose };
