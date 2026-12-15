.pragma library

// Paint ancestry is independent of geometry, anchor margins and layout wrappers.
function enclosingSurface(item) {
    for (let ancestor = item?.parent; ancestor; ancestor = ancestor.parent) {
        if (ancestor.isPhenixSurface)
            return ancestor;
    }
    return null;
}

// Scope roots can themselves be the surface hosting a transient.
function scopeSurface(item) {
    return item?.isPhenixSurface ? item : enclosingSurface(item);
}

function blend(a, b, t) {
    return Qt.rgba(a.r + (b.r - a.r) * t, a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t, a.a + (b.a - a.a) * t);
}

function over(front, back) {
    const t = front.a;
    return Qt.rgba(front.r * t + back.r * (1 - t),
        front.g * t + back.g * (1 - t), front.b * t + back.b * (1 - t), 1);
}

function channel(value) {
    return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
}

function luminance(c) {
    return channel(c.r) * 0.2126 + channel(c.g) * 0.7152 + channel(c.b) * 0.0722;
}

function contrast(a, b) {
    const x = luminance(a), y = luminance(b);
    return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
}

function foreground(preferred, background) {
    if (preferred.a === 1 && contrast(preferred, background) >= 4.5)
        return preferred;
    const dark = Qt.rgba(0, 0, 0, 1), light = Qt.rgba(1, 1, 1, 1);
    return contrast(dark, background) >= contrast(light, background) ? dark : light;
}

// Resolve the visible stroke over the surface it actually replaces.
// Keep the preferred hue where possible, then try palette ink before black/white.
function focusInk(preferred, background, fallback) {
    const accent = over(preferred, background);
    if (contrast(accent, background) >= 3)
        return accent;
    const ink = over(fallback, background);
    if (contrast(ink, background) >= 3)
        return ink;
    return foreground(ink, background);
}

function stateColor(base, tones, selected, hovered, down, enabled, customBase, accent) {
    const ink = foreground(tones.text, over(base, tones.card));
    if (!enabled)
        return blend(base, tones.card, 0.55);
    const selectedBase = selected ? blend(base, customBase ? ink : (accent ?? tones.accent), customBase ? 0.14 : 0.53) : base;
    const currentInk = foreground(tones.text, over(selectedBase, tones.card));
    return down ? blend(selectedBase, currentInk, 0.17)
        : hovered ? blend(selectedBase, currentInk, 0.09) : selectedBase;
}
