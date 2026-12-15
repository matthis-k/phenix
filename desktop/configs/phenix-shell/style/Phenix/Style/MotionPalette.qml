import QtQuick

QtObject {
    id: root

    // Consumers choose an intent; duration changes remain a style decision.
    enum Role { Feedback, Change, Disclosure, Panel, Enter, Exit }
    property real durationScale: 1
    property bool reducedMotion: false
    // Optional per-role overrides. Invalid values retain the built-in preset.
    property var durations: ({})
    property var curves: ({})

    // Reading pauses and travel speed are independent of motion scaling.
    // Motion can still be disabled globally through the usual policy.
    property var marquee: ({})
    readonly property int marqueeStartPauseMs: readingPause(marquee?.startPauseMs, 900)
    readonly property int marqueeEndPauseMs: readingPause(marquee?.endPauseMs, 1000)
    readonly property real marqueePixelsPerSecond: {
        const value = marquee?.pixelsPerSecond;
        return Number.isFinite(value) && value > 0 ? value : 48;
    }

    function readingPause(value, fallback): int {
        return Number.isInteger(value) && value >= 0 && value <= 2147483647 ? value : fallback;
    }

    function marqueeTravelDuration(distance: real): int {
        return Math.max(1, Math.min(2147483647, Math.round(distance * 1000 / marqueePixelsPerSecond)));
    }

    function roleName(role) {
        switch (role) {
        case MotionPalette.Feedback: return "feedback"
        case MotionPalette.Disclosure: return "disclosure"
        case MotionPalette.Panel: return "panel"
        case MotionPalette.Enter: return "enter"
        case MotionPalette.Exit: return "exit"
        default: return "change"
        }
    }

    function duration(role): int {
        if (reducedMotion || !Number.isFinite(durationScale) || durationScale <= 0)
            return 0;
        const fallback = role === MotionPalette.Feedback ? 100
            : role === MotionPalette.Panel ? 320
            : role === MotionPalette.Disclosure ? 220
            : role === MotionPalette.Exit ? 120 : 160;
        const configured = durations?.[roleName(role)];
        const ms = Number.isFinite(configured) && configured >= 0 ? configured : fallback;
        return Math.round(ms * durationScale);
    }

    function easingType(role): int {
        const configured = curves?.[roleName(role)];
        if (Number.isInteger(configured) && configured >= Easing.Linear && configured <= Easing.OutInBounce)
            return configured;
        switch (role) {
        case MotionPalette.Enter: return Easing.OutCubic;
        case MotionPalette.Exit: return Easing.InCubic;
        case MotionPalette.Feedback: return Easing.OutQuad;
        default: return Easing.InOutCubic;
        }
    }
}
