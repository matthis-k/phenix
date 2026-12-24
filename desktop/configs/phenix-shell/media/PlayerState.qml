import QtQml
import Quickshell.Services.Mpris

QtObject {
    id: state

    required property QtObject source
    readonly property string playerKey: source?.dbusName ?? ""

    readonly property string title: source?.trackTitle || qsTr("Unknown track")
    readonly property string subtitle: source?.trackArtist || source?.trackAlbum || ""
    readonly property url artwork: source?.trackArtUrl || ""
    readonly property var trackId: source?.uniqueId
    readonly property bool playing: !!source?.isPlaying
    readonly property bool canControl: !!source?.canControl
    readonly property bool canToggle: canControl && !!source?.canTogglePlaying
    readonly property bool canGoPrevious: canControl && !!source?.canGoPrevious
    readonly property bool canGoNext: canControl && !!source?.canGoNext
    readonly property bool canRaise: !!source?.canRaise
    readonly property bool canStop: canControl && source?.playbackState !== undefined
        && source.playbackState !== MprisPlaybackState.Stopped

    readonly property bool hasProgress: !!source?.lengthSupported && !!source?.positionSupported
        && Number.isFinite(source.length) && source.length > 0
    readonly property real duration: hasProgress ? source.length : 0
    readonly property real position: hasProgress && Number.isFinite(source?.position)
        ? Math.max(0, Math.min(duration, source.position)) : 0
    readonly property bool canSeek: hasProgress && !!source?.canSeek
    readonly property bool canShuffle: canControl && !!source?.shuffleSupported
    readonly property bool shuffle: !!source?.shuffle
    readonly property bool canRepeat: canControl && !!source?.loopSupported
    readonly property int loopState: source?.loopState ?? MprisLoopState.None

    readonly property bool repeatActive: loopState !== MprisLoopState.None
    readonly property bool repeatTrack: loopState === MprisLoopState.Track
    readonly property string repeatLabel: {
        switch (loopState) {
        case MprisLoopState.Track: return qsTr("Repeat track");
        case MprisLoopState.Playlist: return qsTr("Repeat playlist");
        default: return qsTr("Repeat off");
        }
    }

    readonly property bool canSetVolume: canControl && !!source?.volumeSupported
        && Number.isFinite(source.volume) && source.volume >= 0
    readonly property real volumePercent: canSetVolume ? Math.round(source.volume * 100) : 0
    readonly property real currentRate: Number.isFinite(source?.rate) ? source.rate : 1
    readonly property var rateChoices: {
        const min = source?.minRate;
        const max = source?.maxRate;
        if (!canControl || !Number.isFinite(min) || !Number.isFinite(max) || min <= 0 || max <= min)
            return [];
        const conventional = [0.25, 0.5, 0.75, 1, 1.25, 1.5, 1.75, 2, 2.5, 3];
        return [...new Set([min, ...conventional.filter(rate => rate >= min && rate <= max), max])];
    }
    readonly property bool hasRateControl: rateChoices.length > 1
    readonly property real slowerRate: rateChoices.filter(rate => rate < currentRate - 0.0001).pop() ?? 0
    readonly property real fasterRate: rateChoices.find(rate => rate > currentRate + 0.0001) ?? 0

    function playPause(): bool {
        if (!canToggle) return false;
        source.togglePlaying();
        return true;
    }

    function next(): bool {
        if (!canGoNext) return false;
        source.next();
        return true;
    }

    function previous(): bool {
        if (!canGoPrevious) return false;
        source.previous();
        return true;
    }

    function raise() { if (canRaise) source.raise(); }
    function stop() { if (canStop) source.stop(); }
    function toggleShuffle() { if (canShuffle) source.shuffle = !shuffle; }

    function cycleRepeat() {
        if (!canRepeat) return;
        switch (loopState) {
        case MprisLoopState.None: source.loopState = MprisLoopState.Playlist; break;
        case MprisLoopState.Playlist: source.loopState = MprisLoopState.Track; break;
        default: source.loopState = MprisLoopState.None; break;
        }
    }

    function seek(seconds: real, expectedTrack: var) {
        if (canSeek && trackId === expectedTrack && Number.isFinite(seconds))
            source.position = Math.max(0, Math.min(duration, seconds));
    }

    function setVolume(percent: real) {
        if (canSetVolume && Number.isFinite(percent) && percent >= 0)
            source.volume = percent / 100;
    }

    function setRate(rate: real) {
        if (rateChoices.includes(rate))
            source.rate = rate;
    }

    function refreshPosition() {
        if (hasProgress && playing) source.positionChanged();
    }
}
