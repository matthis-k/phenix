// Fixed first-party verbs. A provider cannot supply shell code.
function payload(action) {
    if (!action || typeof action.target !== "string") return null;
    var target = action.target;
    switch (action.verb) {
    case "screenshot": return screenshotCommand(target) ? { service: "screenshot", op: target } : null;
    case "dashboard": return target === "audio" || target === "notifications" ? { service: "dashboard", tab: target } : null;
    case "brightness": return /^(\d|[1-9]\d|100)$/.test(target) ? { service: "brightness", op: "set", value: Number(target) } : null;
    case "session": return target === "shutdown" ? { service: "session", op: target } : null;
    case "audio-application-mute": return target ? { service: "audio", op: "setApplicationMuted", applicationKey: target, muted: true } : null;
    default: return null;
    }
}

function screenshotCommand(operation) {
    switch (operation) {
    case "area": return ["grimblast", "--notify", "copysave", "area"];
    case "window": return ["grimblast", "--notify", "copysave", "active"];
    case "screen": return ["grimblast", "--notify", "copysave", "output"];
    case "read": return ["sh", "-c", "read-image --clipboard | wl-copy && notify-send 'Screen OCR' 'Copied text to clipboard'"];
    case "annotate": return ["annotate", "--clipboard"];
    default: return null;
    }
}

if (typeof module !== "undefined") module.exports = { payload: payload, screenshotCommand: screenshotCommand };
