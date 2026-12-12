pragma Singleton

import QtQml
import Quickshell
import Quickshell.Services.Mpris
import Quickshell.Io
import "../utils"

Singleton {
    id: root

    readonly property var players: Mpris.players.values
    readonly property var playing: players.find(player => player.isPlaying) || null
    property var lastPlaying: null

    // Pausing the compact card must not replace it with an idle player.
    onPlayingChanged: if (playing) lastPlaying = playing

    readonly property var primary: playing
        || (players.includes(lastPlaying) ? lastPlaying : null)
        || players.find(player => player.trackTitle)
        || players[0] || null

    IpcHandler {
        target: IpcTargets.name("media")

        function playPause(): bool {
            const player = root.primary;
            if (!player?.canTogglePlaying) return false;
            player.togglePlaying();
            return true;
        }

        function next(): bool {
            const player = root.primary;
            if (!player?.canGoNext) return false;
            player.next();
            return true;
        }

        function previous(): bool {
            const player = root.primary;
            if (!player?.canGoPrevious) return false;
            player.previous();
            return true;
        }
    }
}
