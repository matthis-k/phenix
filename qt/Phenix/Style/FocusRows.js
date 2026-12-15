.pragma library

function adjacent(rows, current, step) {
    if (!rows.length) return null
    const index = rows.indexOf(current)
    if (index < 0) return boundary(rows, step < 0)
    return rows[(index + step + rows.length) % rows.length]
}

function boundary(rows, last = false) {
    return rows[last ? rows.length - 1 : 0] || null
}

function scrollOffset(y, rowHeight, offset, viewportHeight, contentHeight, origin = 0) {
    const next = y < offset ? y : y + rowHeight > offset + viewportHeight
        ? y + rowHeight - viewportHeight : offset
    return Math.max(origin, Math.min(next, origin + Math.max(0, contentHeight - viewportHeight)))
}
