.pragma library

const latchBand=12

// A column declares its ordered local minimum widths. The path to a
// secondary column reserves the first layout of each preceding column.
function compose(columns) {
    const stops=[{mode:"rail",minimum:0}]
    let offset=0
    for(const variants of columns){
        for(const layout of variants){
            const width=offset+layout.minimum
            if(width>stops[stops.length-1].minimum)
                stops.push({mode:layout.mode,minimum:width})
        }
        if(variants.length)offset+=variants[0].minimum
    }
    return stops
}
function fitting(variants, width) {
    for (let i=variants.length-1;i>=0;--i)
        if (variants[i].minimum<=width)
            return variants[i]
    return variants[0]
}

function adjacent(variants, width, direction, floor, capacity) {
    const index=variants.indexOf(fitting(variants,width))
    const next=variants[index+direction]
    return next && next.minimum>=floor && next.minimum<=capacity ? next : null
}

function caption(layout, variants) {
    switch(layout?.mode) {
    case "rail": return qsTr("Icons only")
    case "family": return qsTr("Tool picker")
    case "quick": return qsTr("Quick settings")
    case "full": return qsTr("Full settings")
    case "notebook-narrow": return qsTr("Notebook rail")
    case "notebook-quick": return qsTr("Quick page controls")
    case "notebook-expanded": return qsTr("Manage pages")
    case "utility": return layout.minimum===variants[1]?.minimum && variants.length>2
        ? qsTr("Compact panel") : qsTr("Panel")
    }
    return ""
}

// A stop is entered at its full width and left below a separate threshold.
function latched(variants, width, previous, floor, capacity) {
    const stops = variants.filter(stop => stop.minimum >= floor && stop.minimum <= capacity)
    if (!stops.length) return fitting(variants, capacity).minimum
    let i = stops.indexOf(fitting(stops, previous))
    while (i+1 < stops.length && width >= stops[i+1].minimum) ++i
    while (i > 0) {
        const upper = stops[i].minimum
        const band = Math.min(latchBand, (upper-stops[i-1].minimum)/3)
        if (width > upper-band) break
        --i
    }
    return stops[i].minimum
}
