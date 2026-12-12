pragma Singleton

import QtQml
import Quickshell
import Quickshell.Services.Mpris

Singleton {
    readonly property var players: Mpris.players.values
    readonly property var playing: players.find(player => player.isPlaying) || null
    property var lastPlaying: null

    // Pausing the compact card must not replace it with an idle player.
    onPlayingChanged: if (playing) lastPlaying = playing

    readonly property var primary: playing
        || (players.includes(lastPlaying) ? lastPlaying : null)
        || players.find(player => player.trackTitle)
        || players[0] || null
}
