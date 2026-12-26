import QtQml
import qs.services

// The launcher's audio results: outputs and streams with their volume, the audio
// page and "mute <application>". Fills "launcher.actions", see
// DesktopActionsBackend.
QtObject {
    id: root

    // An AudioDomain, or a fixture with its state.
    required property var audio
    readonly property string service: "audio"
    readonly property var controls: ["audio", "pipewire", "pipewire-mute"]
    signal changed()
    property Connections observed: Connections {
        target: root.audio
        function onRevisionChanged() { root.changed(); }
    }

    function execute(payload) { return audio.executePayload(payload); }

    function readControl(control) {
        const node = audio.nodeForControl(control);
        if (!node) return null;
        const enabled = !!node.audio;
        const value = enabled ? Math.round((node.audio.volume || 0) * 100) : 0;
        const tint = audio.levelColor(enabled, !!node.audio?.muted, value);
        return { value, enabled, nodeId: node.id, muted: node.audio?.muted === true,
            icon: audio.nodeIcon(node), tint: enabled ? tint : undefined, sliderTint: tint };
    }
    function writeControl(control, value) { return audio.setVolumeById(control.nodeId, value); }

    function roots(host) { return [audioTree(host)]; }

    function scopeRoot(query, context, host) {
        const term = host.queryText(query);
        if (term === "volume")
            return host.intentRoot([host.pageIntent("audio", qsTr("Audio"), "audio-volume-high-symbolic", "secondaryAccent")], query, context);
        if (!term.startsWith("mute ")) return null;
        const app = term.slice("mute ".length);
        const groups = (audio.applicationStreamGroups?.() ?? [])
            .filter(group => group.names.some(name => name.trim().toLowerCase().replace(/\s+/g, " ") === app));
        return host.intentRoot(groups.map(group => ({
            id: "audio.application:" + encodeURIComponent(group.key), title: qsTr("Mute %1").arg(group.label),
            subtitle: groups.length > 1 ? group.key : (group.count === 1 ? qsTr("1 playback stream") : qsTr("%1 playback streams").arg(group.count)),
            icon: "audio-volume-muted-symbolic", accent: "critical", exactSystemIntent: true, explicitSelection: groups.length > 1,
            actionLabel: qsTr("Mute application"),
            payload: { service: "audio", op: "setApplicationMuted", applicationKey: group.key, muted: true }
        })), query, context);
    }

    function audioTree(host) {
        return {
            id: "audio",
            display: {
                title: qsTr("Audio"),
                icon: audio.glyph,
                iconColor: audio.accent
            },
            match: {
                aliases: ["audio", "sound", "volume", "mute"],
                evaluationProfile: host.profiles.group()
            },
            template: "flat-action-group",
            behavior: { filterChildren: true, selectable: false },
            children: audio.outputs.entries.map(function(entry) {
                return {
                    id: "sink-" + entry.id,
                    display: {
                        title: entry.name,
                        subtitle: entry.default ? qsTr("Default output") : qsTr("Output"),
                        icon: entry.iconName,
                        iconColor: entry.iconColor
                    },
                    match: {
                        aliases: ["sink", "output", "speaker", entry.name],
                        evaluationProfile: host.profiles.group()
                    },
                    template: "flat-action-group",
                    behavior: { filterChildren: true },
                    interactions: host.pageInteractions(qsTr("Audio Settings"), { service: "dashboard", tab: "audio" }),
                    switchState: entry.muted,
                    control: entry.control,
                    switchActions: muteActions(entry.switchActions, entry.id, entry.name),
                    children: streamChildren(host, entry.id)
                };
            })
        };
    }

    function streamChildren(host, outputId) {
        var streams = audio.streamEntriesForOutput(outputId);
        return streams.length > 0 ? [{
            id: "streams",
            display: {
                title: qsTr("Streams"),
                subtitle: streams.length + " " + qsTr("active"),
                icon: "audio-x-generic-symbolic",
                iconColor: Config.styling.text1
            },
            match: {
                aliases: ["streams", "apps", "applications"],
                fields: { subtitle: false },
                evaluationProfile: host.profiles.group()
            },
            template: "flat-action-group",
            behavior: { filterChildren: true },
            children: streams.map(function(stream) {
                return {
                    id: "stream-" + stream.id,
                    display: {
                        title: stream.name,
                        subtitle: stream.volume + "%",
                        icon: stream.iconName,
                        iconColor: stream.iconColor
                    },
                    match: {
                        aliases: ["stream", "volume", stream.name],
                        fields: { subtitle: false }
                    },
                    // A stream name is also often an installed app name.
                    // Expose its control only with audio context or in an
                    // explicitly browsed group (empty residual query).
                    behavior: { requiredSearchContext: ["audio", "sound", "volume", "mute", "unmute",
                        "silence", "audible", "stream", "streams", "output", "sink", "speaker", "speakers"] },
                    switchState: stream.muted,
                    control: stream.control,
                    switchActions: muteActions(stream.switchActions, stream.id, stream.name)
                };
            })
        }] : [];
    }

    function muteActions(source, nodeId, name) {
        var actions = source || {};
        return {
            toggle: decorateAction(actions.toggle || {
                id: "toggle",
                title: qsTr("Toggle mute"),
                state: null,
                payload: { service: "audio", op: "toggleMute", nodeId: nodeId }
            }, ["toggle", "mute toggle"], null),
            on: decorateAction(actions.on || {
                id: "on",
                title: qsTr("Mute"),
                state: true,
                payload: { service: "audio", op: "setMuted", nodeId: nodeId, muted: true }
            }, ["mute", "silence"], {
                title: qsTr("Mute %1").arg(name),
                subtitle: qsTr("Silence this audio source"),
                icon: "audio-volume-muted-symbolic"
            }),
            off: decorateAction(actions.off || {
                id: "off",
                title: qsTr("Unmute"),
                state: false,
                payload: { service: "audio", op: "setMuted", nodeId: nodeId, muted: false }
            }, ["unmute", "audible", "sound on"], {
                title: qsTr("Unmute %1").arg(name),
                subtitle: qsTr("Restore audio from this source"),
                icon: "audio-volume-high-symbolic"
            })
        };
    }

    function decorateAction(action, aliases, presentation) {
        return Object.assign({}, action || {}, {
            aliases: aliases || [],
            presentation: presentation || null
        });
    }
}
