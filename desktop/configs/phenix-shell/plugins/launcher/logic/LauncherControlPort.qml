import QtQml
import "InteractionSemantics.js" as Semantics

// Command-side capability for launcher controls. Domain services are injected at
// composition time and hidden from generic command execution.
QtObject {
    id: root

    // Owners of the controls: DesktopActionsBackend.extensions.
    required property var extensions

    function owner(control) {
        return extensions.find(extension => extension.controls?.includes(control.target)) ?? null;
    }

    function adjust(control, delta, stepOverride) {
        if (!control || control.kind !== "slider")
            return adjustment(false, null);

        var direction = Number(delta || 0);
        if (!isFinite(direction) || direction === 0)
            return adjustment(false, null);
        direction = direction < 0 ? -1 : 1;

        var step = stepOverride !== undefined && stepOverride !== null
            ? Number(stepOverride)
            : Number(control.step || 1);
        if (!isFinite(step) || step <= 0)
            return adjustment(false, null);

        var range = Semantics.sliderRange(control);
        if (!range)
            return adjustment(false, null);
        var from = range.from;
        var to = range.to;

        const extension = owner(control);
        const state = extension?.readControl(control);
        if (!state?.enabled || !isFinite(Number(state.value)))
            return adjustment(false, null);
        const value = adjustedValue(Number(state.value), direction, step, from, to);
        const success = value !== null && extension.writeControl(control, value) !== false;
        return adjustment(success, success ? value : null);
    }

    function adjustedValue(current, direction, step, from, to) {
        var value = Number(current) + (direction < 0 ? -1 : 1) * Number(step);
        if (!isFinite(value))
            return null;
        return Math.max(Number(from), Math.min(Number(to), value));
    }

    function setValue(control, value) {
        if (!control || control.kind !== "slider" || !isFinite(Number(value)))
            return false;

        var clamped = Semantics.clampSliderValue(control, Number(value));
        if (clamped === null)
            return false;

        const extension = owner(control);
        return !!extension?.readControl(control)?.enabled && extension.writeControl(control, clamped) !== false;
    }

    function alignedValue(current, delta, step, from, to) {
        return Semantics.alignedValue(current, delta, step, from, to);
    }

    function adjustment(success, value) {
        return {
            success: success === true,
            value: value === null || value === undefined ? null : Number(value)
        };
    }
}
