.pragma library

// A surface chooses a visual template, without replacing the native control.
const rules = {
    "status.indicator": {
        fallback: "underline",
        choices: ["underline", "cell", "terminal"],
        automatic: theme => theme.radius <= theme.unit ? "terminal" : "underline"
    }
};

function resolve(role, requested, theme) {
    if (!Object.prototype.hasOwnProperty.call(rules, role))
        return null;
    const rule = rules[role];
    if (requested === "auto")
        return rule.automatic(theme);
    return rule.choices.includes(requested) ? requested : rule.fallback;
}

// Equal insets give concentric arcs. For unequal insets use the larger
// offset, so a circular inner corner never extends beyond the outer curve.
function nestedRadius(outerRadius, horizontalInset, verticalInset = horizontalInset) {
    return Math.max(0, outerRadius - Math.max(0, horizontalInset, verticalInset));
}
