.pragma library

// All coordinates share one window-local origin. A tooltip may shift along
// an edge, but never into the anchor's clearance region.
function place(anchor, size, viewport, gap) {
    if (!anchor || !size || !viewport || !Number.isFinite(gap) || gap < 0)
        return null;
    const values = [anchor.x, anchor.y, anchor.width, anchor.height, size.width,
        size.height, viewport.x, viewport.y, viewport.width, viewport.height];
    if (values.some(value => !Number.isFinite(value)))
        return null;
    const left = viewport.x + gap;
    const top = viewport.y + gap;
    const right = viewport.x + viewport.width - gap;
    const bottom = viewport.y + viewport.height - gap;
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

    if (below >= top && below + height <= bottom) return { x: centeredX, y: below, side: "below" };
    if (above >= top && above + height <= bottom) return { x: centeredX, y: above, side: "above" };
    if (toRight >= left && toRight + width <= right) return { x: toRight, y: centeredY, side: "right" };
    if (toLeft >= left && toLeft + width <= right) return { x: toLeft, y: centeredY, side: "left" };
    return null;
}
