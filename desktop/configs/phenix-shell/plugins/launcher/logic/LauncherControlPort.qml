import QtQml
import "InteractionSemantics.js" as Semantics

// Command-side capability for launcher controls. Domain services are injected at
// composition time and hidden from generic command execution.
QtObject {
    id: root

    required property var brightness
    required property var audio
    required property var power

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

        switch (control.target) {
        case "brightness": {
            if (!brightness || brightness.available === false)
                return adjustment(false, null);
            var currentBrightness = Number(brightness.percent);
            if (!isFinite(currentBrightness))
                return adjustment(false, null);
            var value = adjustedValue(currentBrightness, direction, step, from, to);
            if (value === null)
                return adjustment(false, null);
            brightness.setPercent(value);
            return adjustment(true, value);
        }
        case "pipewire":
        case "audio": {
            var current = audio.volumePercentById(control.nodeId);
            if (current === null || current === undefined)
                return adjustment(false, null);
            current = Number(current);
            if (!isFinite(current))
                return adjustment(false, null);
            var volume = adjustedValue(current, direction, step, from, to);
            if (volume === null)
                return adjustment(false, null);
            var success = audio.setVolumeById(control.nodeId, volume);
            return adjustment(success, success ? volume : null);
        }
        case "power-profile": {
            if (!power)
                return adjustment(false, null);
            var currentProfile = power.profileIndex(power.profile);
            if (!isFinite(Number(currentProfile)))
                return adjustment(false, null);
            var profile = adjustedValue(Number(currentProfile), direction, step, from, to);
            if (profile === null)
                return adjustment(false, null);
            power.setProfile(power.profileFromIndex(profile));
            return adjustment(true, profile);
        }
        default:
            return adjustment(false, null);
        }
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

        switch (control.target) {
        case "brightness":
            if (!brightness || brightness.available === false)
                return false;
            brightness.setPercent(clamped);
            return true;
        case "pipewire":
        case "audio":
            if (!audio)
                return false;
            return audio.setVolumeById(control.nodeId, clamped);
        case "power-profile":
            if (!power)
                return false;
            power.setProfile(power.profileFromIndex(clamped));
            return true;
        default:
            return false;
        }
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
