pragma ComponentBehavior: Bound

import QtQuick
import qs.services
import "../../services/domains" as Model
import "../../media" as Media

Model.LevelDomain {
    readonly property Playback playback: Playback { source: audio.mediaBackend }
    readonly property Devices outputs: Devices {
        title: qsTr("Output")
        emptyText: qsTr("No output devices found")
        entries: audio.audioBackend.outputEntries
    }
    readonly property Devices inputs: Devices {
        title: qsTr("Input")
        emptyText: qsTr("No input devices found")
        entries: audio.audioBackend.inputEntries
    }
    readonly property string streamsTitle: qsTr("Application streams")
    readonly property var applicationStreams: {
        const seen = new Set();
        const streams = [];
        for (const output of outputs.entries) {
            for (const stream of output.streams || []) {
                const key = streamKey(stream);
                if (seen.has(key)) continue;
                seen.add(key);
                streams.push(stream);
            }
        }
        return streams;
    }
    readonly property var routes: outputs.entries.map(device => ({
        id: device.id, label: device.name, isDefault: device.default
    }))

    function streamKey(stream) { return String(stream.id || stream.name || ""); }

    function selectedRouteId(stream) {
        return stream.targetId || routes.find(route => route.isDefault)?.id || "";
    }

    function makeDefault(isInput, id) {
        if (isInput) return audio.audioBackend.setDefaultInput(id);
        return audio.audioBackend.setDefaultOutput(id);
    }

    function toggleMute(id) { return audio.audioBackend.toggleMuteById(id); }
    function setVolume(id, value) { return audio.audioBackend.setVolumeById(id, value); }
    function moveStream(stream, output) { return audio.audioBackend.moveStreamTo(stream, output); }

    id: audio

    required property QtObject audioBackend
    required property QtObject mediaBackend
    role: "audio"
    label: qsTr("Volume")
    pageTitle: qsTr("Audio")
    glyph: audio.audioBackend.outputIconName
    accent: audio.audioBackend.outputIconColor
    available: !!audio.audioBackend.defaultSink?.audio
    hasMuteControl: true
    alert: muted ? 1 : 0
    muted: audio.audioBackend.outputMuted
    status: muted ? qsTr("Muted") : ""
    value: audio.audioBackend.outputVolume
    adjustmentTarget: audio.audioBackend.defaultSink
    onValueModified: value => audio.audioBackend.setOutputVolume(value)
    onMuteRequested: audio.audioBackend.toggleOutputMute()

    component Playback: QtObject {
        required property QtObject source
        readonly property list<Media.PlayerState> players: source.players
        readonly property Media.PlayerState primary: source.primary
        // Keep the key outside the QObject; a departing provider can be destroyed
        // before the view reconciles the preceding snapshot.
        readonly property var entries: Array.from(players)
            .filter(player => !!player?.playerKey)
            .map(player => ({ key: player.playerKey, playback: player }))
        readonly property int extraPlayers: Math.max(0, players.length - 1)
        readonly property string sectionTitle: qsTr("Media players")
        function layoutReport() { return { mediaPlayerCount: players.length, activeMediaTitle: primary?.title ?? "" }; }
    }

    component Devices: QtObject {
        required property string title
        required property string emptyText
        required property var entries

        readonly property var compactEntries: {
            const promoted = entries.filter(entry => entry && (entry.default
                || entry.streams?.length > 0 || entry.volume >= 100));
            return promoted.length ? promoted : entries.slice(0, 1);
        }
    }

    readonly property string outputDeviceName: audio.audioBackend.outputDeviceName
    readonly property var revision: audio.audioBackend._revision
    function levelColor(available, muted, volume) { return audio.audioBackend.levelColor(available, muted, volume); }
    function isAudioControl(control) { return audio.audioBackend.isAudioControl(control); }
    function nodeForControl(control) { return audio.audioBackend.nodeForControl(control); }
    function nodeIcon(node) { return audio.audioBackend.nodeIcon(node); }
    function streamEntriesForOutput(outputId) { return audio.audioBackend.streamEntriesForOutput(outputId); }
    function applicationStreamGroups() { return audio.audioBackend.applicationStreamGroups?.() ?? []; }
    function volumePercentById(id) { return audio.audioBackend.volumePercentById(id); }
    function setVolumeById(id, percent) { return audio.audioBackend.setVolumeById(id, percent); }
    function executePayload(payload) { return audio.audioBackend.executePayload(payload); }

    readonly property string hoverStatus: {
        if (!available) return qsTr("No output device");
        const level = muted ? qsTr("Muted · %1%").arg(value) : qsTr("Volume: %1%").arg(value);
        return level + "\n" + outputDeviceName;
    }
}
