pragma Singleton

import Quickshell
import Quickshell.Io
import "../../utils"
import "../../media" as Media

Singleton {
    readonly property list<Media.PlayerState> players: Media.PrimaryMprisPlayer.states
    readonly property Media.PlayerState primary: Media.PrimaryMprisPlayer.primary

    IpcHandler {
        target: IpcTargets.name("media")

        function playPause(): bool {
            return Media.PrimaryMprisPlayer.primary?.playPause() ?? false;
        }

        function next(): bool {
            return Media.PrimaryMprisPlayer.primary?.next() ?? false;
        }

        function previous(): bool {
            return Media.PrimaryMprisPlayer.primary?.previous() ?? false;
        }
    }
}
