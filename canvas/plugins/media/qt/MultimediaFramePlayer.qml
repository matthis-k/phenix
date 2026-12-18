pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtMultimedia
import Phenix.Canvas 1.0
import "../../frame-ui/qt" as FrameUi

// Dynamically loaded: Canvas boot and the unloaded media card do not
// depend on Qt Multimedia being installed on the current deployment.
Item {
    id: view
    readonly property var application: Qt.application
    required property url sourceUrl
    required property bool video
    property color surfaceColor: "#25263a"
    property color textColor: "#cdd6f4"
    readonly property bool softwareVideo: GraphicsInfo.api === GraphicsInfo.Software
    readonly property bool playing: playback.playbackState === MediaPlayer.PlayingState
    readonly property bool busy: playback.mediaStatus === MediaPlayer.LoadingMedia ||
                                 playback.mediaStatus === MediaPlayer.BufferingMedia
    property real seekPreview: -1

    Component.onCompleted: {
        if (view.application.state === Qt.ApplicationActive)
            playback.play()
    }
    Connections {
        target: view.application
        function onStateChanged() {
            if (view.application.state !== Qt.ApplicationActive)
                playback.pause()
        }
    }

    function interceptsCanvasInput(scene) {
        const hits = item => item.visible && item.enabled && item.contains(item.mapFromItem(null, scene.x, scene.y))
        return hits(togglePlayback) || hits(seekSlider)
    }
    function timeLabel(milliseconds) {
        const seconds = Math.floor(Math.max(0, milliseconds) / 1000)
        const hours = Math.floor(seconds / 3600)
        const minutes = Math.floor(seconds / 60) % 60
        const remainder = seconds % 60
        const pad = n => String(n).padStart(2, "0")
        return hours > 0 ? hours + ":" + pad(minutes) + ":" + pad(remainder) : minutes + ":" + pad(remainder)
    }
    function toggle() {
        if (playing) {
            playback.pause()
        } else {
            if (playback.mediaStatus === MediaPlayer.EndOfMedia)
                playback.position = 0
            playback.play()
        }
    }

    MediaPlayer {
        id: playback
        source: view.sourceUrl
        audioOutput: AudioOutput {}
        videoOutput: view.video ? (view.softwareVideo ? softwarePicture.videoSink : picture) : null
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        Item {
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.minimumHeight: 0
            clip: true

            VideoOutput {
                id: picture
                anchors.fill: parent
                fillMode: VideoOutput.PreserveAspectFit
                visible: view.video && !view.softwareVideo
            }
            CanvasSoftwareVideo {
                id: softwarePicture
                anchors.fill: parent
                visible: view.video && view.softwareVideo
            }
            Label {
                anchors.centerIn: parent
                width: Math.max(0, parent.width - 16)
                visible: text !== ""
                text: playback.error !== MediaPlayer.NoError ? qsTr("Cannot play this media on this device.") :
                      (view.video && view.softwareVideo && softwarePicture.frameTooLarge) ?
                          qsTr("Video is too large for software preview.") :
                      view.busy ? qsTr("Loading media…") : view.video ? "" : qsTr("Audio")
                textFormat: Text.PlainText
                color: view.textColor
                font.pixelSize: !view.video && !view.busy && playback.error === MediaPlayer.NoError ? 18 : 13
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
            }
        }

        Rectangle {
            Layout.fillWidth: true
            implicitHeight: controlRow.implicitHeight
            color: view.surfaceColor
            RowLayout {
                id: controlRow
                anchors.fill: parent
                anchors.leftMargin: 2
                anchors.rightMargin: 6
                spacing: 3
                FrameUi.VectorAction {
                    id: togglePlayback
                    objectName: "multimedia-play-toggle"
                    enabled: playback.error === MediaPlayer.NoError
                    symbol: view.playing ? "pause" : "play"
                    iconColor: view.textColor
                    Accessible.name: view.playing ? qsTr("Pause") : qsTr("Play")
                    onClicked: view.toggle()
                }
                Slider {
                    id: seekSlider
                    objectName: "multimedia-seek"
                    Layout.fillWidth: true
                    Layout.minimumWidth: 20
                    Accessible.name: qsTr("Playback position")
                    from: 0
                    to: Math.max(1, playback.duration)
                    value: view.seekPreview >= 0 ? view.seekPreview : playback.position
                    enabled: playback.seekable && playback.duration > 0
                    onMoved: {
                        if (pressed)
                            view.seekPreview = value
                        else
                            playback.position = Math.round(value)
                    }
                    onPressedChanged: {
                        if (!pressed && view.seekPreview >= 0) {
                            playback.position = Math.round(view.seekPreview)
                            view.seekPreview = -1
                        }
                    }
                }
                Label {
                    text: view.timeLabel(view.seekPreview >= 0 ? view.seekPreview : playback.position) +
                          (playback.duration > 0 ? " / " + view.timeLabel(playback.duration) : "")
                    color: view.textColor
                    font.pixelSize: 11
                }
            }
        }
    }
}
