import QtQuick
import QtQuick.Controls.Basic as Controls
import QtQuick.Layouts
import Quickshell.Services.Mpris
import qs.services
import "../components" as Shared

Rectangle {
    id: root

    property var player: null
    property bool monitoring: false
    property bool compact: false
    // Lock surfaces keep the real transport without application activation
    // or loading untrusted remote artwork while authentication is active.
    property bool allowDetails: true
    property bool allowRaise: true
    property bool allowArtwork: true
    property int metadataLimit: 0
    property string localIconDirectory: ""
    readonly property bool hasVerticalPaddingRoom: compact && height >= Config.controlMetrics.hitHeight + Config.spacing.lg
    readonly property int compactSideInset: Config.spacing.sm
    readonly property int compactEdgeInset: hasVerticalPaddingRoom ? Config.spacing.xxs : 0
    property int extraPlayers: 0

    signal detailsRequested()
    readonly property bool hasProgress: !!player?.lengthSupported && !!player?.positionSupported
        && Number.isFinite(player.length) && player.length > 0
    readonly property bool canScrub: hasProgress && !!player?.canSeek
    readonly property bool canShuffle: !!player?.canControl && !!player?.shuffleSupported
    readonly property bool canRepeat: !!player?.canControl && !!player?.loopSupported
    readonly property int loopState: player?.loopState ?? MprisLoopState.None
    property bool optionsOpen: false
    readonly property bool canSetVolume: !!player?.canControl && !!player?.volumeSupported
        && Number.isFinite(player.volume) && player.volume >= 0
    readonly property bool canStop: !!player?.canControl
        && player.playbackState !== undefined && player.playbackState !== MprisPlaybackState.Stopped
    readonly property bool hasOptions: canSetVolume || rateChoices.length > 1 || (allowRaise && !!player?.canRaise) || canStop
    readonly property var rateChoices: {
        if (!player?.canControl || !Number.isFinite(player.minRate)
            || !Number.isFinite(player.maxRate) || player.minRate <= 0 || player.maxRate <= player.minRate)
            return [];
        const conventional = [0.25, 0.5, 0.75, 1, 1.25, 1.5, 1.75, 2, 2.5, 3];
        return [...new Set([player.minRate, ...conventional.filter(rate => rate >= player.minRate
            && rate <= player.maxRate), player.maxRate])];
    }
    readonly property real currentRate: Number.isFinite(player?.rate) ? player.rate : 1
    readonly property real slowerRate: rateChoices.filter(rate => rate < currentRate - 0.0001).pop() ?? 0
    readonly property real fasterRate: rateChoices.find(rate => rate > currentRate + 0.0001) ?? 0
    readonly property real volumePercent: canSetVolume ? Math.round(player.volume * 100) : 0

    onPlayerChanged: optionsOpen = false
    onHasOptionsChanged: if (!hasOptions) optionsOpen = false

    function setRate(rate) {
        if (rate > 0 && rateChoices.includes(rate))
            player.rate = rate;
    }

    implicitHeight: compact ? (hasProgress ? 44 : 36) : content.implicitHeight + 20
    radius: Config.styling.shapeRadius
    color: compact ? Config.styling.bg1 : Config.styling.bg3
    visible: player !== null

    function localIcon(name) {
        return localIconDirectory === "" ? undefined : localIconDirectory + "/" + name + ".svg";
    }

    function metadata(value) {
        return metadataLimit > 0 ? value.slice(0, metadataLimit).replace(/[\r\n\t]+/g, " ") : value;
    }

    function timeLabel(seconds) {
        const value = Number.isFinite(seconds) ? Math.max(0, Math.floor(seconds)) : 0;
        const hours = Math.floor(value / 3600);
        const minutes = Math.floor(value / 60) % 60;
        const remainder = String(value % 60).padStart(2, "0");
        return hours > 0 ? hours + ":" + String(minutes).padStart(2, "0") + ":" + remainder
                         : minutes + ":" + remainder;
    }

    function cycleRepeat() {
        if (!canRepeat)
            return;
        player.loopState = loopState === MprisLoopState.None ? MprisLoopState.Playlist
            : loopState === MprisLoopState.Playlist ? MprisLoopState.Track : MprisLoopState.None;
    }

    component TransportButton: Shared.DashboardIconButton {
        Layout.preferredWidth: implicitWidth
        Layout.preferredHeight: implicitHeight
        implicitWidth: root.compact ? 28 : 32
        implicitHeight: root.compact ? 32 : 36
        backgroundColor: "transparent"
        pressedBackgroundColor: Config.styling.bg5
        indicatorOnHover: false
        toolTipText: accessibleName
        iconSource: root.localIcon(iconName) ?? ""
    }

    component ShuffleButton: TransportButton {
        implicitHeight: root.compact ? 32 : 28
        visible: root.canShuffle
        iconName: "media-playlist-shuffle-symbolic"
        Accessible.checkable: true
        Accessible.checked: !!root.player?.shuffle
        iconColor: root.player?.shuffle ? Config.colors.blue : Config.styling.text1
        accessibleName: root.player?.shuffle ? qsTr("Shuffle on") : qsTr("Shuffle off")
        onClicked: root.player.shuffle = !root.player.shuffle
    }

    component RepeatButton: TransportButton {
        implicitHeight: root.compact ? 32 : 28
        visible: root.canRepeat
        iconName: root.loopState === MprisLoopState.Track ? "media-playlist-repeat-song-symbolic" : "media-playlist-repeat-symbolic"
        fallbackIconName: "media-playlist-repeat-symbolic"
        iconColor: root.loopState !== MprisLoopState.None ? Config.colors.blue : Config.styling.text1
        accessibleName: root.loopState === MprisLoopState.Track ? qsTr("Repeat track")
            : root.loopState === MprisLoopState.Playlist ? qsTr("Repeat playlist") : qsTr("Repeat off")
        onClicked: root.cycleRepeat()
    }

    component PlayerAction: Shared.ActionButton {
        id: action

        Layout.preferredWidth: contentItem.implicitWidth + 12
        Layout.preferredHeight: 28
        backgroundColor: "transparent"
        indicatorOnHover: false
        toolTipText: accessibleName

        contentItem: RowLayout {
            anchors.centerIn: parent
            width: implicitWidth
            height: implicitHeight
            spacing: 5

            Shared.Icon {
                iconName: action.iconName
                source: root.localIcon(iconName)
                color: Config.styling.text1
                implicitSize: 13
            }

            Text {
                text: action.text
                color: Config.styling.text0
                font.pixelSize: 12
            }
        }
    }

    Controls.ProgressBar {
        id: compactProgress
        objectName: "compactMediaProgress"
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        anchors.leftMargin: root.compactSideInset
        anchors.rightMargin: root.compactSideInset
        anchors.bottomMargin: root.compactEdgeInset
        height: 11
        visible: root.compact && root.hasProgress
        focusPolicy: Qt.NoFocus
        padding: 0
        // Keep the native range fixed. Qt clamps value immediately; changing
        // tracks can otherwise assign progress before the new duration arrives.
        value: root.hasProgress ? root.positionSeconds / root.player.length : 0
        Accessible.name: qsTr("Playback progress")
        Accessible.description: timing.text

        background: Rectangle {
            y: Math.round((compactProgress.height - height) / 2)
            width: compactProgress.width
            height: Math.max(2, Config.controlMetrics.thinTrackHeight - 1)
            radius: Math.min(height / 2, Config.controlMetrics.thinTrackRadius)
            color: Config.styling.bg4
        }

        contentItem: Item {
            Rectangle {
                id: elapsedTrack
                objectName: "compactMediaProgressFill"
                anchors.verticalCenter: parent.verticalCenter
                anchors.left: compactProgress.mirrored ? undefined : parent.left
                anchors.right: compactProgress.mirrored ? parent.right : undefined
                height: Math.max(2, Config.controlMetrics.thinTrackHeight - 1)
                width: parent.width * compactProgress.position
                radius: Math.min(height / 2, Config.controlMetrics.thinTrackRadius)
                color: Config.colorWithOpacity(Config.colors.blue, 0.65)
            }

            Rectangle {
                id: timingCutout
                anchors.centerIn: parent
                width: timing.implicitWidth + 10
                height: parent.height
                color: root.color

                Text {
                    id: timing
                    objectName: "compactMediaTiming"
                    anchors.centerIn: parent
                    text: qsTr("%1 / %2").arg(root.timeLabel(root.positionSeconds)).arg(root.timeLabel(root.player?.length))
                    color: Config.styling.text1
                    font.pixelSize: 10
                    Accessible.ignored: true
                }

                // Repaint only the part of the glyphs inside the elapsed track's
                // horizontal extent. No shader or extra input target is needed.
                Item {
                    id: elapsedTextClip
                    objectName: "compactMediaElapsedTextClip"
                    readonly property real start: Math.max(timing.x, elapsedTrack.x - timingCutout.x)
                    readonly property real end: Math.min(timing.x + timing.width,
                        elapsedTrack.x + elapsedTrack.width - timingCutout.x)
                    x: start
                    width: Math.max(0, end - start)
                    height: parent.height
                    visible: width > 0
                    clip: true

                    Text {
                        x: timing.x - elapsedTextClip.x
                        y: timing.y
                        text: timing.text
                        font: timing.font
                        color: Config.colors.blue
                        Accessible.ignored: true
                    }
                }
            }
        }
    }

    ColumnLayout {
        id: content
        anchors.fill: parent
        anchors.leftMargin: root.compact ? root.compactSideInset : 10
        anchors.rightMargin: root.compact ? root.compactSideInset : 10
        anchors.topMargin: root.compact ? (root.hasVerticalPaddingRoom ? Config.spacing.xxs : 2) : 10
        anchors.bottomMargin: root.compact
            ? (root.hasProgress ? (root.hasVerticalPaddingRoom ? Config.spacing.md : 10)
                                : (root.hasVerticalPaddingRoom ? Config.spacing.xxs : 2))
            : 10
        spacing: 4

        RowLayout {
            Layout.fillWidth: true
            spacing: 8

            Rectangle {
                Layout.preferredWidth: root.compact ? 28 : 44
                Layout.preferredHeight: root.compact ? 28 : 44
                radius: Math.round(Config.styling.shapeRadius * 0.75)
                color: Config.styling.bg4

                Shared.Icon {
                    anchors.centerIn: parent
                    iconName: "audio-x-generic-symbolic"
                    source: root.localIcon(iconName)
                    implicitSize: root.compact ? 16 : 22
                    color: Config.styling.text1
                    visible: artwork.status !== Image.Ready
                }

                Image {
                    id: artwork
                    anchors.fill: parent
                    source: root.allowArtwork ? (root.player?.trackArtUrl || "") : ""
                    asynchronous: true
                    fillMode: Image.PreserveAspectCrop
                    clip: true
                    sourceSize.width: 96
                    sourceSize.height: 96
                }
            }

            Shared.ActionButton {
                objectName: "mediaDetails"
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                implicitHeight: root.compact ? 32 : 44
                backgroundColor: "transparent"
                enabled: root.compact ? root.allowDetails : root.allowRaise && !!root.player?.canRaise
                accessibleName: !enabled ? title.text
                    : root.compact ? qsTr("Open media controls in Audio") : qsTr("Open media player")
                Accessible.role: enabled ? Accessible.Button : Accessible.StaticText
                accessibleDescription: root.compact && root.extraPlayers > 0
                    ? qsTr("%1 and %n more player(s)", "", root.extraPlayers).arg(title.text) : title.text
                toolTipText: root.compact && root.allowDetails ? accessibleDescription : ""
                onClicked: {
                    if (root.compact && root.allowDetails)
                        root.detailsRequested();
                    else if (!root.compact && root.allowRaise && root.player?.canRaise)
                        root.player.raise();
                }

                contentItem: RowLayout {
                    spacing: 4

                    ColumnLayout {
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        spacing: 2

                        Item {
                            id: titleViewport
                            Layout.fillWidth: true
                            Layout.minimumWidth: 0
                            implicitHeight: title.implicitHeight
                            clip: true

                            readonly property real naturalWidth: Math.ceil(Math.max(titleMetrics.advanceWidth, titleMetrics.boundingRect.width))
                            readonly property real travel: Math.max(0, naturalWidth - width)
                            readonly property bool scrolling: root.compact && root.monitoring
                                && visible && width > 0 && travel > 0 && Config.behaviour.animation.enabled
                            readonly property bool rightToLeft: title.effectiveHorizontalAlignment === Text.AlignRight
                            property real offset: 0

                            function restartMarquee() {
                                marquee.stop();
                                offset = 0;
                                if (scrolling)
                                    marquee.start();
                            }

                            onScrollingChanged: restartMarquee()
                            onTravelChanged: restartMarquee()

                            TextMetrics {
                                id: titleMetrics
                                text: title.text
                                font: title.font
                            }

                            Text {
                                id: title
                                x: !titleViewport.scrolling ? 0
                                    : titleViewport.rightToLeft ? titleViewport.offset - titleViewport.travel
                                    : -titleViewport.offset
                                width: titleViewport.scrolling ? titleViewport.naturalWidth + 2 : titleViewport.width
                                objectName: "mediaTrackTitle"
                                text: root.metadata(root.player?.trackTitle || qsTr("Unknown track"))
                                textFormat: Text.PlainText
                                font.pixelSize: root.compact ? 13 : 14
                                font.bold: true
                                color: Config.styling.text0
                                elide: titleViewport.scrolling ? Text.ElideNone : Text.ElideRight
                                onTextChanged: titleViewport.restartMarquee()
                            }

                            SequentialAnimation {
                                id: marquee
                                loops: Animation.Infinite
                                PauseAnimation { duration: 900 }
                                NumberAnimation {
                                    target: titleViewport
                                    property: "offset"
                                    from: 0
                                    to: titleViewport.travel
                                    duration: Math.max(1, Math.round(titleViewport.travel * 1000 / 48))
                                }
                                PauseAnimation { duration: 200 }
                                PropertyAction { target: titleViewport; property: "offset"; value: 0 }
                            }
                        }

                        Text {
                            Layout.fillWidth: true
                            visible: text !== ""
                            text: root.metadata(root.player?.trackArtist || root.player?.trackAlbum || "")
                            textFormat: Text.PlainText
                            color: Config.styling.text1
                            font.pixelSize: root.compact ? 11 : 12
                            elide: Text.ElideRight
                        }
                    }

                }
            }

            RowLayout {
                visible: !!root.player?.canControl
                spacing: 0

                Item {
                    visible: root.compact && !root.canRepeat && root.canShuffle
                    Layout.preferredWidth: 28
                }

                RepeatButton {
                    objectName: "overviewMediaRepeat"
                    visible: root.compact && root.canRepeat
                }

                TransportButton {
                    objectName: "mediaPrevious"
                    iconName: "media-skip-backward-symbolic"
                    accessibleName: qsTr("Previous track")
                    enabled: !!root.player?.canGoPrevious
                    opacity: enabled ? 1 : 0.4
                    onClicked: root.player.previous()
                }

                TransportButton {
                    id: toggle
                    objectName: "mediaPlayPause"
                    implicitWidth: root.compact ? 34 : 42
                    implicitHeight: root.compact ? 32 : 42
                    iconName: root.player?.isPlaying ? "media-playback-pause-symbolic" : "media-playback-start-symbolic"
                    accessibleName: root.player?.isPlaying ? qsTr("Pause") : qsTr("Play")
                    enabled: !!root.player?.canTogglePlaying
                    onClicked: root.player.togglePlaying()

                    contentItem: Item {
                        Rectangle {
                            anchors.centerIn: parent
                            width: root.compact ? 28 : 36
                            height: width
                            radius: width / 2
                            color: !toggle.enabled ? Config.styling.bg4
                                : toggle.hovered ? Config.styling.text0 : Config.colors.blue
                        }
                        Shared.Icon {
                            anchors.centerIn: parent
                            iconName: toggle.iconName
                            source: root.localIcon(iconName)
                            color: toggle.enabled ? Config.styling.bg1 : Config.styling.text2
                            implicitSize: root.compact ? 16 : 20
                        }
                    }
                }

                TransportButton {
                    objectName: "mediaNext"
                    iconName: "media-skip-forward-symbolic"
                    accessibleName: qsTr("Next track")
                    enabled: !!root.player?.canGoNext
                    opacity: enabled ? 1 : 0.4
                    onClicked: root.player.next()
                }

                ShuffleButton {
                    objectName: "overviewMediaShuffle"
                    visible: root.compact && root.canShuffle
                }

                Item {
                    visible: root.compact && root.canRepeat && !root.canShuffle
                    Layout.preferredWidth: 28
                }
            }

            TransportButton {
                objectName: "mediaOptions"
                visible: !root.compact && root.hasOptions
                implicitWidth: 28
                iconName: "view-more-symbolic"
                fallbackIconName: "open-menu-symbolic"
                iconColor: root.optionsOpen ? Config.colors.blue : Config.styling.text1
                accessibleName: root.optionsOpen ? qsTr("Hide playback options") : qsTr("Show playback options")
                onClicked: root.optionsOpen = !root.optionsOpen
            }
        }

        RowLayout {
            Layout.fillWidth: true
            visible: !root.compact && (root.hasProgress || root.canShuffle || root.canRepeat)
            spacing: 6

            Text {
                visible: root.hasProgress
                text: root.timeLabel(progress.pressed ? progress.value : root.positionSeconds)
                color: Config.styling.text1
                font.pixelSize: 11
            }

            Controls.Slider {
                id: progress
                objectName: "mediaProgress"
                Layout.fillWidth: true
                implicitHeight: 28
                enabled: root.canScrub
                opacity: root.hasProgress ? 1 : 0
                from: 0
                to: root.hasProgress ? root.player.length : 1
                stepSize: 0
                live: true
                Accessible.name: qsTr("Playback position")
                Accessible.description: root.timeLabel(value) + " / " + root.timeLabel(to)

                readonly property real shownPosition: pressed ? position : Math.min(1, root.positionSeconds / to)
                readonly property real shownVisualPosition: mirrored ? 1 - shownPosition : shownPosition
                property var scrubPlayer: null
                property int scrubTrack: -1
                property real pendingPosition: -1

                function syncPosition() {
                    if (!pressed)
                        value = root.positionSeconds;
                }

                Connections {
                    target: root
                    function onPositionSecondsChanged() { progress.syncPosition(); }
                }

                Component.onCompleted: syncPosition()
                onPressedChanged: {
                    if (pressed) {
                        scrubPlayer = root.player;
                        scrubTrack = root.player?.uniqueId ?? -1;
                        pendingPosition = -1;
                        return;
                    }
                    // Do not write to a replacement track after a drag.
                    if (pendingPosition >= 0 && root.canScrub && scrubPlayer === root.player
                        && scrubTrack === root.player.uniqueId)
                        root.player.position = pendingPosition;
                    scrubPlayer = null;
                    syncPosition();
                }
                onMoved: {
                    if (pressed)
                        pendingPosition = value;
                }
                Keys.onLeftPressed: event => nudge(event, mirrored ? 5 : -5)
                Keys.onRightPressed: event => nudge(event, mirrored ? -5 : 5)

                function nudge(event, seconds) {
                    if (!root.canScrub)
                        return;
                    root.player.position = Math.max(0, Math.min(to, root.positionSeconds + seconds));
                    event.accepted = true;
                }

                background: Rectangle {
                    x: progress.leftPadding
                    y: (progress.height - height) / 2
                    width: progress.availableWidth
                    height: Config.controlMetrics.thinTrackHeight
                    radius: Config.controlMetrics.thinTrackRadius
                    color: Config.styling.bg5
                    border.width: progress.visualFocus ? 1 : 0
                    border.color: Config.styling.text0

                    Rectangle {
                        width: parent.width * progress.shownPosition
                        anchors.left: progress.mirrored ? undefined : parent.left
                        anchors.right: progress.mirrored ? parent.right : undefined
                        height: parent.height
                        radius: Config.controlMetrics.thinTrackRadius
                        color: Config.colors.blue
                    }
                }

                handle: Rectangle {
                    visible: root.canScrub && (progress.hovered || progress.pressed || progress.visualFocus)
                    x: progress.leftPadding + (progress.availableWidth - width) * progress.shownVisualPosition
                    y: (progress.height - height) / 2
                    width: 10
                    height: 10
                    radius: 5
                    color: Config.colors.blue
                }
            }

            Text {
                visible: root.hasProgress
                text: root.timeLabel(root.player?.length)
                color: Config.styling.text1
                font.pixelSize: 11
            }

            ShuffleButton { objectName: "mediaShuffle" }
            RepeatButton { objectName: "mediaRepeat" }
        }

        ColumnLayout {
            visible: !root.compact && root.optionsOpen && root.hasOptions
            Layout.fillWidth: true
            Layout.topMargin: 3
            spacing: 5

            Rectangle {
                Layout.fillWidth: true
                Layout.preferredHeight: 1
                color: Config.styling.bg5
            }

            RowLayout {
                visible: root.canSetVolume
                Layout.fillWidth: true
                spacing: 8

                Text {
                    text: qsTr("Player volume")
                    color: Config.styling.text1
                    font.pixelSize: 12
                }

                Shared.StyledSlider {
                    id: volume
                    objectName: "mediaVolume"
                    Layout.fillWidth: true
                    enabled: root.canSetVolume
                    from: 0
                    to: Math.max(100, root.volumePercent, pressed ? dragMaximum : 0)
                    stepSize: 1
                    Accessible.name: qsTr("Player volume")

                    property real dragMaximum: 100
                    property var dragPlayer: null

                    property real pendingVolume: -1

                    function syncVolume() {
                        if (!pressed)
                            value = root.volumePercent;
                    }

                    Connections {
                        target: root
                        function onVolumePercentChanged() { volume.syncVolume(); }
                    }

                    Component.onCompleted: syncVolume()
                    onPressedChanged: {
                        if (pressed) {
                            dragPlayer = root.player;
                            dragMaximum = to;
                            pendingVolume = -1;
                        } else {
                            if (pendingVolume >= 0 && root.canSetVolume && dragPlayer === root.player)
                                root.player.volume = pendingVolume / 100;
                            dragPlayer = null;
                            syncVolume();
                        }
                    }
                    onMoved: {
                        if (pressed)
                            pendingVolume = value;
                        else if (root.canSetVolume)
                            root.player.volume = value / 100;
                    }
                }

                Text {
                    Layout.minimumWidth: 33
                    horizontalAlignment: Text.AlignRight
                    text: qsTr("%1%").arg(volume.pressed ? Math.round(volume.value) : root.volumePercent)
                    color: Config.styling.text0
                    font.pixelSize: 12
                }
            }

            RowLayout {
                visible: root.rateChoices.length > 1
                Layout.fillWidth: true
                spacing: 2

                Text {
                    Layout.fillWidth: true
                    text: qsTr("Playback speed")
                    color: Config.styling.text1
                    font.pixelSize: 12
                }

                TransportButton {
                    objectName: "mediaSlower"
                    implicitHeight: 28
                    enabled: root.slowerRate > 0
                    opacity: enabled ? 1 : 0.35
                    iconName: "list-remove-symbolic"
                    accessibleName: qsTr("Slower")
                    onClicked: root.setRate(root.slowerRate)
                }

                Text {
                    objectName: "mediaRate"
                    Layout.minimumWidth: 42
                    horizontalAlignment: Text.AlignHCenter
                    text: qsTr("%1×").arg(root.currentRate.toLocaleString(Qt.locale(), "g", 4))
                    color: Config.styling.text0
                    font.pixelSize: 12
                    font.bold: true
                }

                TransportButton {
                    objectName: "mediaFaster"
                    implicitHeight: 28
                    enabled: root.fasterRate > 0
                    opacity: enabled ? 1 : 0.35
                    iconName: "list-add-symbolic"
                    accessibleName: qsTr("Faster")
                    onClicked: root.setRate(root.fasterRate)
                }
            }

            RowLayout {
                Layout.fillWidth: true
                visible: root.canStop || (root.allowRaise && !!root.player?.canRaise)
                spacing: 4

                Item { Layout.fillWidth: true }

                PlayerAction {
                    objectName: "mediaStop"
                    visible: root.canStop
                    text: qsTr("Stop")
                    iconName: "media-playback-stop-symbolic"
                    accessibleName: qsTr("Stop playback")
                    onClicked: if (root.canStop) root.player.stop()
                }

                PlayerAction {
                    objectName: "mediaOpen"
                    visible: root.allowRaise && !!root.player?.canRaise
                    text: qsTr("Open player")
                    iconName: "go-jump-symbolic"
                    accessibleName: qsTr("Open media player")
                    onClicked: if (root.allowRaise && root.player?.canRaise) root.player.raise()
                }
            }
        }
    }

    readonly property real positionSeconds: hasProgress && Number.isFinite(player.position)
        ? Math.max(0, Math.min(player.length, player.position)) : 0

    Timer {
        interval: 1000
        repeat: true
        running: root.monitoring && root.visible && root.hasProgress && !!root.player?.isPlaying
        onTriggered: root.player.positionChanged()
    }
}
