.pragma library

// All coordinates share one window-local origin. A tooltip may shift along
// an edge, but never into the anchor's clearance region.
function place(anchor, size, viewport, gap, preferred = ["below", "above", "right", "left"], edgeInset = gap) {
    if (!anchor || !size || !viewport || !Number.isFinite(gap) || gap < 0
            || !Number.isFinite(edgeInset) || edgeInset < 0)
        return null;
    const values = [anchor.x, anchor.y, anchor.width, anchor.height, size.width,
        size.height, viewport.x, viewport.y, viewport.width, viewport.height];
    if (values.some(value => !Number.isFinite(value)))
        return null;
    const left = viewport.x + edgeInset;
    const top = viewport.y + edgeInset;
    const right = viewport.x + viewport.width - edgeInset;
    const bottom = viewport.y + viewport.height - edgeInset;
    const width = size.width;
    const height = size.height;
    if (width <= 0 || height <= 0 || width > right - left || height > bottom - top)
        return null;
    if (anchor.width <= 0 || anchor.height <= 0 || anchor.x >= viewport.x + viewport.width
            || anchor.y >= viewport.y + viewport.height || anchor.x + anchor.width <= viewport.x
            || anchor.y + anchor.height <= viewport.y)
        return null;

    const centeredX = Math.max(left, Math.min(Math.round(anchor.x + (anchor.width - width) / 2), right - width));
    const centeredY = Math.max(top, Math.min(Math.round(anchor.y + (anchor.height - height) / 2), bottom - height));
    const below = Math.ceil(anchor.y + anchor.height + gap);
    const above = Math.floor(anchor.y - height - gap);
    const toRight = Math.ceil(anchor.x + anchor.width + gap);
    const toLeft = Math.floor(anchor.x - width - gap);

    for (const side of preferred) {
        if (side === "below" && below >= top && below + height <= bottom) return { x: centeredX, y: below, side };
        if (side === "above" && above >= top && above + height <= bottom) return { x: centeredX, y: above, side };
        if (side === "right" && toRight >= left && toRight + width <= right) return { x: toRight, y: centeredY, side };
        if (side === "left" && toLeft >= left && toLeft + width <= right) return { x: toLeft, y: centeredY, side };
    }
    return null;
}
