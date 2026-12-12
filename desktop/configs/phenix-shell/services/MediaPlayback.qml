pragma Singleton

import QtQml
import Quickshell
import Quickshell.Io
import "../utils"
import "../media" as Media

Singleton {
    readonly property var players: Media.PrimaryMprisPlayer.players
    readonly property var primary: Media.PrimaryMprisPlayer.primary

    IpcHandler {
        target: IpcTargets.name("media")

        function playPause(): bool {
            return Media.PrimaryMprisPlayer.playPause();
        }

        function next(): bool {
            return Media.PrimaryMprisPlayer.next();
        }

        function previous(): bool {
            return Media.PrimaryMprisPlayer.previous();
        }
    }
}
