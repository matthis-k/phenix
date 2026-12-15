pragma Singleton

import QtQml
import Quickshell
import Quickshell.Services.Mpris

Singleton {
    id: root

    readonly property var players: Mpris.players.values
    readonly property list<PlayerState> states: registry.states
    readonly property PlayerState primary: {
        const playing = states.find(player => player.playing);
        if (playing) return playing;
        if (states.includes(registry.lastPlaying)) return registry.lastPlaying;
        return states.find(player => player.source?.trackTitle) || states[0] || null;
    }

    // Pausing the compact card must not replace it with an idle player.
    readonly property PlayerState playing: states.find(player => player.playing) || null
    onPlayingChanged: if (playing) registry.lastPlaying = playing

    onPlayersChanged: registry.sync()
    Component.onCompleted: { registry.ready = true; registry.sync(); }


    QtObject {
        id: registry
        property list<PlayerState> states
        property PlayerState lastPlaying: null
        property bool ready: false

        function sync() {
            if (!ready) return;
            const previous = Array.from(states);
            const next = root.players.map(source =>
                previous.find(state => state.source === source)
                || factory.createObject(registry, { source }));
            if (previous.length === next.length && previous.every((state, index) => state === next[index]))
                return;
            states = next;
            for (const state of previous) {
                if (!next.includes(state)) state.destroy();
            }
        }

    }

    Component {
        id: factory
        PlayerState {}
    }
}
