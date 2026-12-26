import QtQml
import qs.services
import "../../logic/EvaluationProfiles.js" as EvalProfiles
import "../../../../services/domains" as Model

QtObject {
    required property Model.AudioDomain audio
    required property Model.EnergyDomain energy

    readonly property var tracer: Logger.scope("backend.actions.audio", { category: "backend" })
    readonly property var prof: Profiler.scope("backend.actions.audio", { category: "backend" })

    function roots(context) {
        tracer.trace("roots", function() { return { count: 2 }; });
        return [audioTree(), brightnessTree()];
    }

    function audioTree() {
        return {
            id: "audio",
            display: {
                title: qsTr("Audio"),
                icon: audio.glyph,
                iconColor: audio.accent
            },
            match: {
                aliases: ["audio", "sound", "volume", "mute"],
                evaluationProfile: EvalProfiles.groupProfile()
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
                        evaluationProfile: EvalProfiles.groupProfile()
                    },
                    template: "flat-action-group",
                    behavior: { filterChildren: true },
                    interactions: {
                        settings: {
                            label: qsTr("Audio Settings"),
                            recipe: [["run-service", { service: "dashboard", tab: "audio" }]],
                            dismiss: "dismiss"
                        }
                    },
                    switchState: entry.muted,
                    control: entry.control,
                    switchActions: muteActions(entry.switchActions, entry.id, entry.name),
                    children: streamChildren(entry.id)
                };
            })
        };
    }

    function streamChildren(outputId) {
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
                evaluationProfile: EvalProfiles.groupProfile()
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

    function brightnessTree() {
        return {
            id: "brightness",
            display: {
                title: qsTr("Brightness"),
                subtitle: energy.brightness.available ? qsTr("Screen brightness") : qsTr("Backlight unavailable"),
                icon: "display-brightness-symbolic",
                iconColor: energy.brightness.accent
            },
            match: {
                aliases: ["brightness", "backlight", "screen"],
                evaluationProfile: EvalProfiles.groupProfile()
            },
            template: "flat-action-group",
            behavior: { filterChildren: true },
            children: [{
                id: "brightness-volume",
                display: {
                    title: qsTr("Brightness"),
                    subtitle: energy.brightness.available ? (energy.brightness.value + "%") : qsTr("Unavailable"),
                    icon: "display-brightness-symbolic",
                    iconColor: energy.brightness.accent
                },
                match: {
                    aliases: ["brightness", "level", "slider"],
                    fields: { subtitle: false }
                },
                control: {
                    kind: "slider",
                    target: "brightness",
                    from: 0,
                    to: 100,
                    step: 5,
                    value: energy.brightness.value
                }
            }]
        };
    }
}
