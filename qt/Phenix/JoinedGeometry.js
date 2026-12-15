.pragma library

const epsilon = 0.01;
const separate = [false, false, false, false];

function close(a, b) { return Math.abs(a - b) <= epsilon; }

function boxes(container) {
    return container.children.filter(child => child.visible && child.width > 0 && child.height > 0)
        .map(child => ({ item: child, x: child.x, y: child.y,
            w: child.width, h: child.height, right: child.x + child.width,
            bottom: child.y + child.height }));
}

// Resolve only contiguous horizontal/vertical runs or complete rectangular
// grids. Empty cells, spans, unrelated children, and overlaps do not join.
function seams(control, container, gapLimit) {
    if (!container)
        return separate;
    const items = boxes(container);
    if (items.length < 2)
        return separate;
    if (items.some(box => !box.item.phenixGroupMember))
        return separate;
    const sorted = items.sort((a, b) => close(a.y, b.y) ? a.x - b.x : a.y - b.y);
    const rows = [];
    for (const box of sorted) {
        if (!rows.length || !close(rows[rows.length - 1][0].y, box.y))
            rows.push([]);
        rows[rows.length - 1].push(box);
    }
    const first = rows[0], columns = first.length;
    const gapOk = gap => gap >= -epsilon && gap <= gapLimit;
    for (let r = 0; r < rows.length; ++r) {
        const row = rows[r];
        if (row.length !== columns)
            return separate;
        if (r > 0 && !gapOk(row[0].y - rows[r - 1][0].bottom))
            return separate;
        for (let c = 0; c < columns; ++c) {
            const box = row[c];
            if (!close(box.h, row[0].h) || !close(box.x, first[c].x) || !close(box.w, first[c].w)
                    || (c > 0 && !gapOk(box.x - row[c - 1].right)))
                return separate;
        }
    }
    for (let r = 0; r < rows.length; ++r) {
        const c = rows[r].findIndex(box => box.item === control);
        if (c >= 0)
            return [r > 0 || c > 0, r > 0 || c < columns - 1,
                r < rows.length - 1 || c < columns - 1, r < rows.length - 1 || c > 0];
    }
    return separate;
}
