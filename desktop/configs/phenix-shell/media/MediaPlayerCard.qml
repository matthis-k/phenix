import QtQuick
import QtQuick.Controls.Basic as Controls
import QtQuick.Layouts
import qs.services
import "../components" as Shared

Rectangle {
    id: root

    property PlayerState playback: null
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
    property bool optionsOpen: false
    readonly property bool hasOptions: !!playback && (playback.canSetVolume || playback.hasRateControl
        || (allowRaise && playback.canRaise) || playback.canStop)

    onPlaybackChanged: {
        optionsOpen = false;
        progress?.discardEdit();
        volume?.discardEdit();
        progress?.syncPosition();
        volume?.syncVolume();
    }
    onHasOptionsChanged: if (!hasOptions) optionsOpen = false

    implicitHeight: compact ? (playback?.hasProgress ? 44 : 36) : content.implicitHeight + 20
    radius: Config.styling.shapeRadius
    color: compact ? Config.styling.bg1 : Config.styling.bg3
    visible: playback !== null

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

    component TransportButton: Shared.DashboardIconButton {
        Layout.preferredWidth: implicitWidth
        Layout.preferredHeight: implicitHeight
        Layout.fillHeight: parent === playbackControls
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
        visible: !!root.playback?.canShuffle
        iconName: "media-playlist-shuffle-symbolic"
        Accessible.checkable: true
        Accessible.checked: !!root.playback?.shuffle
        iconColor: root.playback?.shuffle ? Config.colors.blue : Config.styling.text1
        accessibleName: root.playback?.shuffle ? qsTr("Shuffle on") : qsTr("Shuffle off")
        onClicked: root.playback?.toggleShuffle()
    }

    component RepeatButton: TransportButton {
        implicitHeight: root.compact ? 32 : 28
        visible: !!root.playback?.canRepeat
        iconName: root.playback?.repeatTrack ? "media-playlist-repeat-song-symbolic" : "media-playlist-repeat-symbolic"
        fallbackIconName: "media-playlist-repeat-symbolic"
        iconColor: root.playback?.repeatActive ? Config.colors.blue : Config.styling.text1
        accessibleName: root.playback?.repeatLabel ?? ""
        onClicked: root.playback?.cycleRepeat()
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

            Shared.SemanticLabel {
                text: action.text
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
        visible: root.compact && !!root.playback?.hasProgress
        focusPolicy: Qt.NoFocus
        padding: 0
        // Keep the native range fixed. Qt clamps value immediately; changing
        // tracks can otherwise assign progress before the new duration arrives.
        value: root.playback?.hasProgress ? (root.playback?.position ?? 0) / root.playback.duration : 0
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

                Shared.SemanticLabel {
                    role: Shared.SemanticLabel.Caption
                    id: timing
                    objectName: "compactMediaTiming"
                    anchors.centerIn: parent
                    text: qsTr("%1 / %2").arg(root.timeLabel((root.playback?.position ?? 0))).arg(root.timeLabel(root.playback?.duration))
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
            ? (root.playback?.hasProgress ? (root.hasVerticalPaddingRoom ? Config.spacing.md : 10)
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
                    source: root.allowArtwork ? (root.playback?.artwork || "") : ""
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
                enabled: root.compact ? root.allowDetails : root.allowRaise && !!root.playback?.canRaise
                accessibleName: !enabled ? title.text
                    : root.compact ? qsTr("Open media controls in Audio") : qsTr("Open media player")
                Accessible.role: enabled ? Accessible.Button : Accessible.StaticText
                accessibleDescription: root.compact && root.extraPlayers > 0
                    ? qsTr("%1 and %n more player(s)", "", root.extraPlayers).arg(title.text) : title.text
                toolTipText: root.compact && root.allowDetails ? accessibleDescription : ""
                onClicked: {
                    if (root.compact && root.allowDetails)
                        root.detailsRequested();
                    else if (!root.compact && root.allowRaise && root.playback?.canRaise)
                        root.playback.raise();
                }

                contentItem: RowLayout {
                    spacing: 4

                    ColumnLayout {
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        spacing: 2

                        Shared.MarqueeLabel {
                            id: title
                            Layout.fillWidth: true
                            Layout.minimumWidth: 0
                            autoplay: true
                            motionEnabled: root.monitoring && Config.behaviour.animation.enabled
                            labelObjectName: "mediaTrackTitle"
                            text: root.metadata(root.playback?.title ?? "")
                            font.pixelSize: root.compact ? 13 : 14
                            font.bold: true
                            color: Config.styling.text0
                        }

                        Shared.SemanticLabel {
                            role: Shared.SemanticLabel.Supporting
                            Layout.fillWidth: true
                            visible: text !== ""
                            text: root.metadata(root.playback?.subtitle ?? "")
                            textFormat: Text.PlainText
                            elide: Text.ElideRight
                        }
                    }

                }
            }

            Shared.ControlGroup {
                id: playbackControls
                visible: !!root.playback?.canControl

                Item {
                    visible: root.compact && !root.playback?.canRepeat && !!root.playback?.canShuffle
                    Layout.preferredWidth: 28
                }

                RepeatButton {
                    objectName: "overviewMediaRepeat"
                    visible: root.compact && !!root.playback?.canRepeat
                }

                TransportButton {
                    objectName: "mediaPrevious"
                    iconName: "media-skip-backward-symbolic"
                    accessibleName: qsTr("Previous track")
                    enabled: !!root.playback?.canGoPrevious
                    opacity: enabled ? 1 : 0.4
                    onClicked: root.playback.previous()
                }

                TransportButton {
                    id: toggle
                    objectName: "mediaPlayPause"
                    implicitWidth: root.compact ? 34 : 42
                    implicitHeight: root.compact ? 32 : 42
                    iconName: root.playback?.playing ? "media-playback-pause-symbolic" : "media-playback-start-symbolic"
                    accessibleName: root.playback?.playing ? qsTr("Pause") : qsTr("Play")
                    enabled: !!root.playback?.canToggle
                    onClicked: root.playback?.playPause()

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
                    enabled: !!root.playback?.canGoNext
                    opacity: enabled ? 1 : 0.4
                    onClicked: root.playback.next()
                }

                ShuffleButton {
                    objectName: "overviewMediaShuffle"
                    visible: root.compact && !!root.playback?.canShuffle
                }

                Item {
                    visible: root.compact && !!root.playback?.canRepeat && !root.playback?.canShuffle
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
            visible: !root.compact && !!(root.playback?.hasProgress || root.playback?.canShuffle || root.playback?.canRepeat)
            spacing: 6

            Shared.SemanticLabel {
                role: Shared.SemanticLabel.Caption
                visible: !!root.playback?.hasProgress
                text: root.timeLabel(progress.pressed ? progress.value : (root.playback?.position ?? 0))
            }

            Controls.Slider {
                id: progress
                objectName: "mediaProgress"
                Layout.fillWidth: true
                implicitHeight: 28
                enabled: !!root.playback?.canSeek
                opacity: root.playback?.hasProgress ? 1 : 0
                from: 0
                to: root.playback?.hasProgress ? root.playback.duration : 1
                stepSize: 0
                live: true
                Accessible.name: qsTr("Playback position")
                Accessible.description: root.timeLabel(value) + " / " + root.timeLabel(to)

                readonly property real shownPosition: pressed ? position : Math.min(1, (root.playback?.position ?? 0) / to)
                readonly property real shownVisualPosition: mirrored ? 1 - shownPosition : shownPosition
                property var scrubPlayer: null
                property var scrubTrack
                property real pendingPosition: -1

                function discardEdit() {
                    scrubPlayer = null;
                    pendingPosition = -1;
                }

                function syncPosition() {
                    if (!pressed)
                        value = (root.playback?.position ?? 0);
                }

                Connections {
                    target: root.playback
                    function onPositionChanged() { progress?.syncPosition(); }
                }

                Component.onCompleted: syncPosition()
                onPressedChanged: {
                    if (pressed) {
                        scrubPlayer = root.playback;
                        scrubTrack = root.playback?.trackId;
                        pendingPosition = -1;
                        return;
                    }
                    // Do not write to a replacement track after a drag.
                    if (pendingPosition >= 0 && scrubPlayer === root.playback)
                        root.playback?.seek(pendingPosition, scrubTrack);
                    discardEdit();
                    syncPosition();
                }
                onMoved: {
                    if (pressed && scrubPlayer === root.playback)
                        pendingPosition = value;
                }
                Keys.onLeftPressed: event => nudge(event, mirrored ? 5 : -5)
                Keys.onRightPressed: event => nudge(event, mirrored ? -5 : 5)

                function nudge(event, seconds) {
                    if (!root.playback?.canSeek)
                        return;
                    root.playback.seek(root.playback.position + seconds, root.playback.trackId);
                    event.accepted = true;
                }

                background: Rectangle {
                    x: progress.leftPadding
                    y: (progress.height - height) / 2
                    width: progress.availableWidth
                    height: Config.controlMetrics.thinTrackHeight
                    radius: Config.controlMetrics.thinTrackRadius
                    color: Config.controlTones.groove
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
                    visible: !!root.playback?.canSeek && (progress.hovered || progress.pressed || progress.visualFocus)
                    x: progress.leftPadding + (progress.availableWidth - width) * progress.shownVisualPosition
                    y: (progress.height - height) / 2
                    width: 10
                    height: 10
                    radius: 5
                    color: Config.colors.blue
                }
            }

            Shared.SemanticLabel {
                role: Shared.SemanticLabel.Caption
                visible: !!root.playback?.hasProgress
                text: root.timeLabel(root.playback?.duration)
            }

            Shared.ControlGroup {
                visible: !!(root.playback?.canShuffle || root.playback?.canRepeat)
                ShuffleButton { objectName: "mediaShuffle" }
                RepeatButton { objectName: "mediaRepeat" }
            }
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
                visible: !!root.playback?.canSetVolume
                Layout.fillWidth: true
                spacing: 8

                Shared.SemanticLabel {
                    role: Shared.SemanticLabel.Supporting
                    text: qsTr("Player volume")
                }

                Shared.StyledSlider {
                    id: volume
                    objectName: "mediaVolume"
                    Layout.fillWidth: true
                    enabled: !!root.playback?.canSetVolume
                    from: 0
                    to: Math.max(100, (root.playback?.volumePercent ?? 0), pressed ? dragMaximum : 0)
                    stepSize: 1
                    Accessible.name: qsTr("Player volume")

                    property real dragMaximum: 100
                    property var dragPlayer: null

                    property real pendingVolume: -1

                    function discardEdit() {
                        dragPlayer = null;
                        pendingVolume = -1;
                    }

                    function syncVolume() {
                        if (!pressed)
                            value = (root.playback?.volumePercent ?? 0);
                    }

                    Connections {
                        target: root.playback
                        function onVolumePercentChanged() { volume?.syncVolume(); }
                    }

                    Component.onCompleted: syncVolume()
                    onPressedChanged: {
                        if (pressed) {
                            dragPlayer = root.playback;
                            dragMaximum = to;
                            pendingVolume = -1;
                        } else {
                            if (pendingVolume >= 0 && dragPlayer === root.playback)
                                root.playback?.setVolume(pendingVolume);
                            discardEdit();
                            syncVolume();
                        }
                    }
                    onMoved: {
                        if (pressed) {
                            if (dragPlayer === root.playback)
                                pendingVolume = value;
                        } else
                            root.playback?.setVolume(value);
                    }
                }

                Shared.SemanticLabel {
                    Layout.minimumWidth: 33
                    horizontalAlignment: Text.AlignRight
                    text: qsTr("%1%").arg(volume.pressed ? Math.round(volume.value) : (root.playback?.volumePercent ?? 0))
                }
            }

            RowLayout {
                visible: !!root.playback?.hasRateControl
                Layout.fillWidth: true
                spacing: 2

                Shared.SemanticLabel {
                    role: Shared.SemanticLabel.Supporting
                    Layout.fillWidth: true
                    text: qsTr("Playback speed")
                }

                TransportButton {
                    objectName: "mediaSlower"
                    implicitHeight: 28
                    enabled: (root.playback?.slowerRate ?? 0) > 0
                    opacity: enabled ? 1 : 0.35
                    iconName: "list-remove-symbolic"
                    accessibleName: qsTr("Slower")
                    onClicked: root.playback?.setRate(root.playback.slowerRate)
                }

                Shared.SemanticLabel {
                    role: Shared.SemanticLabel.Action
                    objectName: "mediaRate"
                    Layout.minimumWidth: 42
                    horizontalAlignment: Text.AlignHCenter
                    text: qsTr("%1×").arg((root.playback?.currentRate ?? 1).toLocaleString(Qt.locale(), "g", 4))
                }

                TransportButton {
                    objectName: "mediaFaster"
                    implicitHeight: 28
                    enabled: (root.playback?.fasterRate ?? 0) > 0
                    opacity: enabled ? 1 : 0.35
                    iconName: "list-add-symbolic"
                    accessibleName: qsTr("Faster")
                    onClicked: root.playback?.setRate(root.playback.fasterRate)
                }
            }

            RowLayout {
                Layout.fillWidth: true
                visible: !!root.playback?.canStop || (root.allowRaise && !!root.playback?.canRaise)
                spacing: 4

                Item { Layout.fillWidth: true }

                PlayerAction {
                    objectName: "mediaStop"
                    visible: !!root.playback?.canStop
                    text: qsTr("Stop")
                    iconName: "media-playback-stop-symbolic"
                    accessibleName: qsTr("Stop playback")
                    onClicked: if (root.playback?.canStop) root.playback.stop()
                }

                PlayerAction {
                    objectName: "mediaOpen"
                    visible: root.allowRaise && !!root.playback?.canRaise
                    text: qsTr("Open player")
                    iconName: "go-jump-symbolic"
                    accessibleName: qsTr("Open media player")
                    onClicked: if (root.allowRaise && root.playback?.canRaise) root.playback.raise()
                }
            }
        }
    }

    Timer {
        interval: 1000
        repeat: true
        running: root.monitoring && root.visible && !!root.playback?.hasProgress && !!root.playback?.playing
        onTriggered: root.playback?.refreshPosition()
    }
}
