.pragma library

function insetRadius(radius, inset) {
    return Math.max(0, radius - Math.max(0, inset));
}

// Corner order: upper left, upper right, lower right, lower left.
function corners(radii, inset, cap, seams, uniform) {
    const values = radii.map((radius, i) => seams[i] ? 0 : Math.min(cap, insetRadius(radius, inset)));
    if (!uniform)
        return values;
    const largest = Math.max(...values);
    return values.map((value, i) => seams[i] ? 0 : largest);
}

// Unpainted wrappers don't consume radius. Only a genuinely even inset gets
// a concentric contour, but palette scope follows the nearest Surface even
// when the geometry is asymmetric, shifted, or transformed.
function enclosing(item) {
    let child = item;
    let x = 0, y = 0;
    let untransformed = true;
    const close = (a, b) => Math.abs(a - b) <= 0.01;
    for (let parent = child?.parent; parent; parent = child.parent) {
        untransformed = untransformed && child.scale === 1 && child.rotation === 0;
        x += child.x;
        y += child.y;
        if (parent.isPhenixSurface) {
            const aligned = untransformed && x >= 0 && close(x, y)
                && close(x, parent.width - x - item.width)
                && close(y, parent.height - y - item.height);
            return { surface: parent, inset: aligned ? x : -1 };
        }
        child = parent;
    }
    return null;
}
