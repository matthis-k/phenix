import QtQml
import qs.services

QtObject {
    readonly property var tracer: Logger.scope("audio.presentation", { category: "audio" })
    readonly property var prof: Profiler.scope("audio.presentation", { category: "audio" })

    function streamName(stream) {
        if (!stream) return "Unknown";
        const props = stream.properties || {};
        const mediaName = props["media.name"];
        const appName = props["application.name"];
        if (mediaName && appName) return `${mediaName} - ${appName}`;
        if (mediaName) return mediaName;
        if (appName) return appName;
        return stream.description || stream.name || "Unknown stream";
    }

    function streamIconName(stream) {
        if (!stream) return "audio-x-generic-symbolic";
        const props = stream.properties || {};
        return props["application.icon-name"] || "audio-x-generic-symbolic";
    }

    function humanName(node) {
        return node ? (node.description || node.name || "") : "";
    }

    function volumePercent(node) {
        return node ? Math.round((node.audio?.volume || 0) * 100) : 0;
    }

    // State is semantic; views do not decide palette colors themselves.
    function levelState(available, muted, volume) {
        if (!available) return "unavailable";
        if (muted) return "muted";
        return volume <= 0 ? "zero" : "active";
    }

    function levelColor(available, muted, volume) {
        switch (levelState(available, muted, volume)) {
        case "unavailable": return Config.colors.overlay1;
        case "muted": return Config.styling.text2;
        case "zero": return Config.styling.warning;
        default: return Config.colors.blue;
        }
    }

    function outputGlyph(available, muted, volume) {
        if (!available || muted || volume <= 0) return "volume-off";
        if (volume < 34) return "volume-low";
        if (volume < 67) return "volume-medium";
        return "volume-high";
    }

    function volumeIconName(node, inputNode) {
        const available = !!node?.audio;
        const muted = !!node?.audio?.muted;
        const volume = volumePercent(node);
        if (inputNode) {
            return available && (muted || volume <= 0)
                ? "microphone-sensitivity-muted-symbolic" : "audio-input-microphone-symbolic";
        }
        switch (outputGlyph(available, muted, volume)) {
        case "volume-off": return "audio-volume-muted-symbolic";
        case "volume-low": return "audio-volume-low-symbolic";
        case "volume-medium": return "audio-volume-medium-symbolic";
        default: return "audio-volume-high-symbolic";
        }
    }

    function deviceIconName(node, inputNode) {
        const props = node?.properties || {};
        const descriptor = [props["device.form-factor"], props["device.icon-name"],
            props["node.icon-name"]].filter(Boolean).join(" ").toLowerCase();
        if (!inputNode) {
            if (/headphones/.test(descriptor)) return "audio-headphones-symbolic";
            if (/headset|hands-free/.test(descriptor)) return "audio-headset-symbolic";
        }
        return volumeIconName(node, inputNode);
    }
}
