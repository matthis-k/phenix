function normalize(value) {
    return String(value || "").trim().toLowerCase().replace(/[-_\s]+/g, " ");
}

function raw(value) {
    return String(value || "").trim().toLowerCase();
}

function actionRole(action) {
    if (!action)
        return "";
    if (action.role)
        return String(action.role).trim().toLowerCase().replace(/\s+/g, "-");
    if (action.semantic)
        return String(action.semantic).trim().toLowerCase().replace(/\s+/g, "-");

    const id = raw(action.id || action.actionId || "");
    const label = normalize(action.label || action.title || "");

    if (/^(new|new-instance|new-window|new-window-action|open-new-window)$/.test(id)
            || /^(new|new instance|new window)$/.test(label))
        return "new-instance";
    if (/^(open-)?(settings?|preferences?|app-settings|vpn-settings|wifi-settings|bluetooth-settings|configure)$/.test(id)
            || /^(open )?(settings?|preferences?|app settings|wi-fi settings|bluetooth settings|vpn settings)$/.test(label))
        return "settings";
    if (/^(remove|delete|uninstall)([-_].*)?$/.test(id)
            || /^(remove|delete|uninstall)( .*)?$/.test(label))
        return "remove";
    if (/^(open-folder|open-resource|open-location|reveal|show-in-folder|open-file-location)$/.test(id)
            || /^(open folder|open containing folder|show in folder|reveal)$/.test(label))
        return "related-resource";
    if (/^copy-expression(-result)?$/.test(id) || /^copy expression( and result)?$/.test(label))
        return "copy-expression";
    if (/^copy-path$/.test(id) || /^copy path$/.test(label))
        return "copy-path";
    if (/^copy-(command|launch-command|launch)$/.test(id) || /^copy (launch )?command$/.test(label))
        return "copy-command";
    if (/^copy(-result)?$/.test(id) || /^copy( result)?$/.test(label))
        return "copy";
    if (/^(continue|continue-calculation|continue-with-result)$/.test(id)
            || /^(continue|continue calculation|continue with result)$/.test(label))
        return "continue";
    if (/^(toggle|toggle-mute|toggle-control)$/.test(id))
        return "toggle";
    if (/^(off|disable|disconnect|decrease|decrement|left)$/.test(id))
        return "off";
    if (/^(on|enable|connect|increase|increment|right)$/.test(id))
        return "on";
    if (/^(mute|mute-toggle)$/.test(id))
        return "mute";
    return "";
}

function dismissalOverride(action) {
    if (!action)
        return "";
    const value = action.dismiss !== undefined ? action.dismiss
        : action.dismissal !== undefined ? action.dismissal
        : action.dismissPolicy;
    if (value === true || value === "dismiss" || value === "close" || value === "dismissed")
        return "dismiss";
    if (value === false || value === "keep" || value === "keep-open" || value === "open")
        return "keep";
    return "";
}

function actionKeepsOpen(action) {
    if (!action)
        return false;
    const override = dismissalOverride(action);
    if (override)
        return override === "keep";
    if (action.keepOpen === true)
        return true;
    if (action.keepOpen === false)
        return false;
    const role = actionRole(action);
    return ["copy", "copy-expression", "copy-path", "copy-command", "copy-extended",
        "continue", "toggle", "on", "off", "mute", "adjust", "set", "confirm",
        "expand", "help", "action-menu", "navigation"].indexOf(role) >= 0;
}

function actionRoleMatches(action, role) {
    const actionRoleValue = actionRole(action);
    return actionRoleValue === role;
}

function findActionByRole(actions, role) {
    for (let i = 0; i < (actions || []).length; i += 1) {
        if (actionRoleMatches(actions[i], role))
            return actions[i];
    }
    return null;
}

function valueControlKind(target) {
    if (!target)
        return "";
    if (target.control && target.control.kind === "slider")
        return "slider";
    if (target.switchActions)
        return "switch";
    return "";
}

function sliderRange(control) {
    const c = control || {};
    const from = Number(c.from === undefined || c.from === null ? 0 : c.from);
    const to = Number(c.to === undefined || c.to === null ? 100 : c.to);
    if (!isFinite(from) || !isFinite(to) || from > to)
        return null;
    return { from: from, to: to, low: from, high: to };
}

function clampSliderValue(control, value) {
    const range = sliderRange(control);
    if (!range || !isFinite(Number(value)))
        return null;
    return Math.max(range.from, Math.min(range.to, Number(value)));
}

function sliderDirectValue(control, digit) {
    const range = sliderRange(control);
    const numericDigit = Number(digit);
    if (!range || !isFinite(numericDigit) || numericDigit < 0 || numericDigit > 9)
        return null;
    const step = Number(control && control.step ? control.step : 1);
    if (range.from === 0 && range.to <= 9 && (!isFinite(step) || step === 1)) {
        if (numericDigit < range.from || numericDigit > range.to)
            return null;
        return numericDigit;
    }
    let value = range.from + (range.to - range.from) * (numericDigit / 10);
    if (isFinite(step) && step > 0)
        value = Math.round(value / step) * step;
    return Math.max(range.from, Math.min(range.to, value));
}

function sliderStepFor(control, coarse) {
    if (coarse)
        return 20;
    const step = Number(control && control.step ? control.step : 1);
    return isFinite(step) && step > 0 ? step : 1;
}

function alignedValue(current, direction, step, from, to) {
    const low = Number(from === undefined || from === null ? 0 : from);
    const high = Number(to === undefined || to === null ? 100 : to);
    const unit = Number(step) > 0 ? Number(step) : 1;
    const sign = Number(direction) < 0 ? -1 : 1;
    const value = Number(current);
    if (![low, high, unit, value].every(isFinite) || low > high)
        return null;
    let base = low + (sign < 0 ? Math.floor((value - low) / unit) : Math.ceil((value - low) / unit)) * unit;
    if (Math.abs(base - value) < 0.0001)
        base += sign * unit;
    return Math.max(low, Math.min(high, base));
}

function directActionFromKey(keyName) {
    const key = String(keyName || "").toLowerCase();
    const map = {
        h: "decrease",
        l: "increase",
        o: "related-resource",
        s: "settings",
        delete: "remove",
        "?": "help",
        "/": "help"
    };
    return map[key] || "";
}

function isDigitKey(keyName) {
    return /^[0-9]$/.test(String(keyName || ""));
}

function resolvedSemanticRole(action) {
    const role = actionRole(action);
    if (role === "copy-expression")
        return "copy-expression";
    if (role === "copy-path")
        return "copy-path";
    if (role === "copy-command")
        return "copy-command";
    if (role === "copy")
        return "copy";
    return role;
}

function shortcutLabelForAction(action) {
    if (!action)
        return "";
    if (action.shortcut)
        return String(action.shortcut);
    if (action.keyHint)
        return String(action.keyHint);
    return "";
}

if (typeof module !== "undefined") {
    module.exports = {
        normalize: normalize,
        raw: raw,
        actionRole: actionRole,
        dismissalOverride: dismissalOverride,
        actionKeepsOpen: actionKeepsOpen,
        actionRoleMatches: actionRoleMatches,
        findActionByRole: findActionByRole,
        valueControlKind: valueControlKind,
        sliderRange: sliderRange,
        clampSliderValue: clampSliderValue,
        sliderDirectValue: sliderDirectValue,
        sliderStepFor: sliderStepFor,
        alignedValue: alignedValue,
        directActionFromKey: directActionFromKey,
        isDigitKey: isDigitKey,
        resolvedSemanticRole: resolvedSemanticRole,
        shortcutLabelForAction: shortcutLabelForAction
    };
}
