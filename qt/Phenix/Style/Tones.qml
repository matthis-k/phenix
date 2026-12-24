import QtQuick
import "Paint.js" as Paint

QtObject {
    id: root
    property bool dark: true
    property color backdrop: dark ? "#11111b" : "#dce0e8"
    property color window: dark ? "#181825" : "#eef0f6"
    property color card: dark ? "#252537" : "#ffffff"
    property color control: dark ? "#393b51" : "#e2e6ef"
    property color border: groove
    property color groove: dark ? "#585b70" : "#bcc0cc"
    property color accent: dark ? "#89b4fa" : "#315caa"
    property color mutedText: Qt.alpha(text, 0.72)
    property color onAccent: Paint.foreground(window, accent)
    property color text: dark ? "#cdd6f4" : "#24283a"

    property var paletteColors: ({})
    property var accentRoles: ({ primary: root.accent, secondary: "mauve",
        success: "green", warning: "yellow", danger: "red" })

    readonly property var warnedAccents: new Set()

    function validAccent(value) {
        return typeof value === "string" ? /^#([0-9a-f]{6}|[0-9a-f]{8})$/i.test(value)
            : value !== null && value !== undefined
                && [value.r, value.g, value.b, value.a].every(n => Number.isFinite(n) && n >= 0 && n <= 1);
    }

    function resolveAccent(name, fallback) {
        const defaultColor = validAccent(fallback) ? fallback : root.accent;
        if (!name)
            return defaultColor;
        const has = (map, key) => map && Object.prototype.hasOwnProperty.call(map, key);
        const isRole = has(accentRoles, name);
        const value = isRole ? accentRoles[name] : name;
        const candidate = isRole && validAccent(value) ? value
            : has(paletteColors, value) ? paletteColors[value] : undefined;
        if (validAccent(candidate))
            return candidate;
        const problem = String(name) + " → " + String(value);
        if (!warnedAccents.has(problem)) {
            warnedAccents.add(problem);
            console.warn("Phenix: missing or invalid palette accent (" + problem + "); using style default");
        }
        return defaultColor;
    }

    property list<color> surfaceSteps: [window, card, control, groove]

    function surfaceTone(depth) {
        const steps = surfaceSteps.length ? surfaceSteps : [window, card, control, groove];
        return steps[Math.max(0, Math.min(steps.length - 1, depth))];
    }

    function actionOutline(surface, tint) {
        const target = Paint.contrast(tint, surface) >= 3.2 ? tint : Paint.foreground(text, surface);
        let low = 0;
        let high = 1;
        for (let i = 0; i < 10; ++i) {
            const middle = (low + high) / 2;
            if (Paint.contrast(Paint.blend(surface, target, middle), surface) >= 3.2)
                high = middle;
            else
                low = middle;
        }
        return Paint.blend(surface, target, high);
    }

    function actionFill(surface, tint, toned) {
        return toned ? Paint.blend(surface, tint, 0.17) : surface;
    }

    function actionInk(preferred, background) {
        return Paint.foreground(preferred, background);
    }

    function controlPaint(base, selected, hovered, down, enabled, customBase) {
        return Paint.stateColor(base, root, selected, hovered, down, enabled, customBase);
    }
}
