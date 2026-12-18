.pragma library

function group(tool) {
    return tool.group?.compact_label || tool.group?.label || ""
}

function local(tool, label) {
    label = String(label || "").trim()
    if (!tool.group) return label
    const prefixes = [tool.group.label, tool.group.compact_label]
    // Older guide descriptors are also used as search aliases. They do
    // not need a verb on a surface that already identifies the group.
    if (tool.group.mode === "construct")
        prefixes.push("Construction guides", "Guides", "Construction", "Construct")
    if (tool.group.mode === "draw") prefixes.push("Shapes", "Draw")
    const lower = label.toLowerCase()
    for (const prefix of prefixes) {
        if (!prefix) continue
        if (!lower.startsWith(String(prefix).toLowerCase())) continue
        const rest = label.slice(prefix.length)
        if (!/^(\s|[:\/·–—])/.test(rest)) continue
        const tail = rest.replace(/^[\s:\/·–—]+/, "")
        if (tail) return tail.charAt(0).toUpperCase() + tail.slice(1)
    }
    return label
}

function name(tool) {
    return local(tool, tool.browse_label || tool.label)
}

function family(tool) {
    return local(tool, tool.variant?.family_label || tool.browse_label || tool.label)
}

function geometry(tool) {
    return tool.group?.mode || ""
}

function geometryModes(tools) {
    return ["draw", "construct"].filter(mode => tools.some(t => geometry(t) === mode))
}

function qualified(tool, label) {
    const category = group(tool)
    if (!category || category.toLowerCase() === label.toLowerCase()) return label
    const mode = geometry(tool)
    if (!mode) return category + " / " + label
    return category + " / " + (mode === "draw" ? qsTr("Draw") : qsTr("Construct")) + " / " + label
}

function normalized(text) {
    return String(text || "").toLowerCase().trim().replace(/[\s/·]+/g, " ")
}

function matches(tool, query) {
    const term = normalized(query)
    const category = group(tool)
    const child = name(tool)
    const full = tool.group?.label || ""
    const mode = geometry(tool)
    const aliases = mode === "construct" ? ["construct", "guides", "construction guides"]
        : mode === "draw" ? ["draw", "shapes"] : []
    const alternativeNames = []
    for (const alias of aliases) alternativeNames.push(alias, alias + " " + child, child + " " + alias)
    return [...alternativeNames,
            tool.label, category, full, tool.variant?.label, tool.variant?.primary === tool.id ? family(tool) : "", child,
            qualified(tool, child), child + " " + category, full + " " + child,
            tool.label + " " + full]
           .some(value => normalized(value).includes(term))
}
