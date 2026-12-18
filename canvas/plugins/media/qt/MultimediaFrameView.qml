pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Window
import "../../frame-ui/qt" as FrameUi

Item {
    id: view
    objectName: "multimedia-frame-view"
    readonly property var application: Qt.application
    required property var frame
    required property var services
    property color surfaceColor: "#25263a"
    property color textColor: "#cdd6f4"
    property color accentColor: "#89b4fa"
    property bool allowInlinePlayer: true
    // Optionally narrow this to safe content coordinates supplied by Main.
    property rect inlineClipRect: Qt.rect(0, 0, 0, 0)
    readonly property string frameId: String(frame?.id || "")
    readonly property string frameContext: String(frame?.context || frame?.notebook_page || "")
    readonly property string kind: String(frame?.kind || "")
    readonly property string title: String(frame?.label || frame?.title || frame?.name || "")
    readonly property string sourceHost: {
        const supplied = String(frame?.source_host || "")
        // URL is never loaded here. Show only the host, never its credentials,
        // path or query, if a bridge does not supply a display host.
        const match = /^https?:\/\/([^/?#]+)/i.exec(String(frame?.url || ""))
        return supplied || (match ? match[1].split("@").pop() : "")
    }
    readonly property bool webImage: kind === "web_image"
    readonly property bool youTube: kind === "youtube"
    readonly property bool video: kind === "video"
    readonly property bool localMedia: video || kind === "audio"
    readonly property string kindLabel: youTube ? qsTr("YouTube") : webImage ? qsTr("Web image") :
                                                    video ? qsTr("Video") : qsTr("Audio")

    property bool loading: false
    property string status: ""
    property url localUrl: ""
    property string mime: ""
    property bool gifPlaying: false
    property string playbackLease: ""
    property string inlineLease: ""
    property string inlineState: ""
    property rect lastInlineRect
    property string previewRequest: ""
    property bool previewLoading: false
    property string youtubeTitle: ""
    property url youtubePreview: ""
    property url videoPoster: ""
    readonly property bool youtubeInlineSupported: !!(services && services.youTubeInlineSupported)
    readonly property bool youtubeDesktopSupported: !!(services && services.youTubeDesktopSupported)
    property string desktopPlayerVideo: ""
    readonly property bool youtubePreviewSupported: !!(services && typeof services.requestYouTubePreview === "function")
    readonly property bool inlineActive: inlineLease !== ""
    readonly property string displayTitle: youtubeTitle || title || kindLabel
    readonly property bool cleanVideoPreview: !inlineActive && !loading && !status &&
        (video && localVideoPoster.visible && localVideoPoster.status === Image.Ready ||
         youTube && youtubeThumbnail.visible && youtubeThumbnail.status === Image.Ready)

    clip: true
    onFrameIdChanged: resetIdentity()
    onFrameContextChanged: resetIdentity()
    onKindChanged: resetIdentity()
    onAllowInlinePlayerChanged: if (!allowInlinePlayer) stopInline()
    onVisibleChanged: {
        if (visible)
            previewTimer.restart()
        else
            stopInline()
    }
    Component.onCompleted: previewTimer.restart()

    Timer {
        id: previewTimer
        interval: 0
        onTriggered: {
            if (view.webImage) {
                // Recreated frames only check the temporary cache. Explicit
                // paste or Load image are the only paths allowed to fetch.
                if (view.visible && view.frameId && !String(view.localUrl) && !view.loading &&
                    typeof view.services?.requestWebMediaFrame === "function" &&
                    view.services.requestWebMediaFrame(view.frameId, false))
                    view.loading = true
            } else if (view.video) {
                if (view.visible && view.frameId && !String(view.videoPoster) &&
                    typeof view.services?.requestVideoPoster === "function")
                    view.services.requestVideoPoster(view.frameId)
            } else view.requestPreview(false)
        }
    }
    Timer {
        interval: 33
        repeat: true
        running: view.inlineActive
        onTriggered: view.syncInlineGeometry()
    }
    onLocalUrlChanged: {
        if (localMedia && String(localUrl)) {
            player.setSource("MultimediaFramePlayer.qml", {
                "sourceUrl": localUrl, "video": video, "surfaceColor": surfaceColor, "textColor": textColor
            })
        } else {
            player.source = ""
        }
    }

    Component.onDestruction: {
        stopInline()
        releasePlayback()
    }
    Connections {
        target: view.application
        function onStateChanged() {
            if (view.application.state !== Qt.ApplicationActive) {
                view.gifPlaying = false
                view.stopInline()
            }
        }
    }

    function requestPreview(fetch) {
        if (!visible || !youTube || !frameId || !youtubePreviewSupported ||
                (!fetch && previewRequest === frameId))
            return
        previewRequest = frameId
        if (fetch) {
            previewLoading = true
            status = ""
        }
        if (services.requestYouTubePreview(frameId, fetch) === false && fetch) {
            previewLoading = false
            status = qsTr("Could not request the YouTube preview.")
        }
    }
    function resetIdentity() {
        stopInline()
        reset()
        previewRequest = ""
        previewLoading = false
        youtubeTitle = ""
        youtubePreview = ""
        videoPoster = ""
        previewTimer.restart()
    }
    function inlineGeometry() {
        const window = view.Window.window
        if (!visible || !allowInlinePlayer || !window || body.width <= 0 || body.height <= 0)
            return Qt.rect(0, 0, 0, 0)
        // A clean thumbnail hides the browser footer. Reserve that row
        // before opening the native player so it never covers the controls.
        const playbackHeight = body.height - (!youtubeFooter.visible && view.youTube && view.youtubeInlineSupported
                                              ? youtubeFooter.Layout.preferredHeight : 0)
        const a = body.mapToItem(null, 0, 0)
        const b = body.mapToItem(null, body.width, 0)
        const c = body.mapToItem(null, 0, playbackHeight)
        const d = body.mapToItem(null, body.width, playbackHeight)
        // Android hosts a native rectangular player above Qt. Never let it
        // float outside a clipped or visibly rotated Canvas frame.
        const tolerance = 0.05
        if (Math.abs(b.y - a.y) > tolerance || Math.abs(c.x - a.x) > tolerance ||
                Math.abs(d.x - b.x) > tolerance || Math.abs(d.y - c.y) > tolerance)
            return Qt.rect(0, 0, 0, 0)
        const viewport = inlineClipRect.width > 0 && inlineClipRect.height > 0 ?
                inlineClipRect : Qt.rect(0, 0, window.width, window.height)
        const left = Math.ceil(a.x), top = Math.ceil(a.y)
        const right = Math.floor(b.x), bottom = Math.floor(c.y)
        if (right - left < 200 || bottom - top < 200 || left < viewport.x || top < viewport.y ||
                right > viewport.x + viewport.width || bottom > viewport.y + viewport.height)
            return Qt.rect(0, 0, 0, 0)
        return Qt.rect(left, top, right - left, bottom - top)
    }
    function stopInline() {
        const old = inlineLease
        inlineLease = ""
        inlineState = ""
        desktopPlayerVideo = ""
        if (old && services && typeof services.stopYouTubeInline === "function")
            services.stopYouTubeInline(old)
    }
    function syncInlineGeometry() {
        if (!inlineActive)
            return
        const rect = inlineGeometry()
        if (rect.width <= 0) {
            stopInline()
            status = qsTr("Fit the whole frame on screen to play here.")
            return
        }
        if (rect.x !== lastInlineRect.x || rect.y !== lastInlineRect.y ||
                rect.width !== lastInlineRect.width || rect.height !== lastInlineRect.height) {
            lastInlineRect = rect
            if (services.updateYouTubeInlineGeometry(inlineLease, rect) === false)
                stopInline()
        }
    }
    function openInBrowser() {
        stopInline()
        if (services.openMultimediaExternal(frameId) === false)
            status = qsTr("Could not open YouTube.")
    }
    function startInline() {
        const rect = inlineGeometry()
        if (rect.width <= 0) {
            status = qsTr("Zoom in and fit the whole frame on screen to play here.")
            return
        }
        status = ""
        inlineState = "loading"
        inlineLease = frameId
        lastInlineRect = rect
        if (services.startYouTubeInline(frameId, rect) === false) {
            stopInline()
            status = qsTr("Could not start here. You can still open YouTube in your browser.")
        } else if (youtubeDesktopSupported) {
            const id = services.youTubeInlineVideoId(frameId)
            if (!id) {
                stopInline()
                status = qsTr("This video could not start here.")
            } else {
                desktopPlayerVideo = id
                desktopPlayer.setSource("YouTubeDesktopPlayer.qml", {"videoId": id})
            }
        }
    }
    function releasePlayback() {
        const old = playbackLease
        playbackLease = ""
        // Clear the Loader first so no player still holds the staged file.
        player.source = ""
        if (old && services && typeof services.releaseMultimediaPlayback === "function")
            services.releaseMultimediaPlayback(old)
    }
    function reset() {
        loading = false
        status = ""
        localUrl = ""
        mime = ""
        gifPlaying = false
        releasePlayback()
    }
    function localFile(url) {
        return String(url).startsWith("file:")
    }
    function start() {
        if (loading || !frameId || !services)
            return
        if (youTube) {
            if (youtubeInlineSupported)
                startInline()
            else
                openInBrowser()
            return
        }
        reset()
        loading = true
        if (localMedia)
            playbackLease = frameId
        const queued = webImage ? services.requestWebMediaFrame(frameId, true) : services.requestMultimediaPlayback(frameId)
        if (queued === false) {
            loading = false
            releasePlayback()
            status = webImage ? qsTr("Could not request the image.") : qsTr("Could not prepare playback.")
        }
    }
    // Called by the canvas native tablet router; only actual controls
    // divert the stylus. Navigation and drawing remain available elsewhere.
    function interceptsCanvasInput(scene) {
        if (!visible || !contains(mapFromItem(null, scene.x, scene.y)))
            return false
        const hits = item => item.visible && item.enabled && item.contains(item.mapFromItem(null, scene.x, scene.y))
        return hits(closeActivity) || hits(thumbnailAction) || hits(primary) || hits(browserFallback) || hits(previewFallback) ||
               hits(animationControl) || (inlineActive && youtubeDesktopSupported && hits(desktopPlayer)) ||
               (player.item && player.item.interceptsCanvasInput(scene))
    }

    Connections {
        target: view.services
        ignoreUnknownSignals: true
        function onYouTubePreviewReady(id, title, preview, error) {
            if (!view.youTube || String(id) !== view.frameId || String(id) !== view.previewRequest)
                return
            if (title)
                view.youtubeTitle = title
            if (view.localFile(preview))
                view.youtubePreview = preview
            if (view.previewLoading && !view.youtubeTitle && !String(view.youtubePreview))
                view.status = error || qsTr("No YouTube preview is available.")
            view.previewLoading = false
        }
        function onYouTubeInlineStatus(id, state, error) {
            if (!view.inlineActive || String(id) !== view.inlineLease)
                return
            if (state === "closed" || state === "error") {
                view.inlineLease = ""
                view.inlineState = ""
                view.desktopPlayerVideo = ""
                if (state === "error")
                    view.status = error || qsTr("Could not play here. Open YouTube in your browser.")
                return
            }
            view.inlineState = state
        }
        function onVideoPosterReady(id, poster) {
            if (view.video && String(id) === view.frameId && view.localFile(poster))
                view.videoPoster = poster
        }
        function onMultimediaPlaybackReady(id, url, error) {
            if (String(id) !== view.frameId || !view.loading || !view.localMedia)
                return
            view.loading = false
            if (error || !view.localFile(url)) {
                view.releasePlayback()
                view.status = error || qsTr("No local media is available.")
                return
            }
            view.localUrl = url
        }
        function onWebMediaFrameReady(id, localUrl, mime, error) {
            if (String(id) !== view.frameId || !view.webImage)
                return
            view.loading = false
            if (error || !view.localFile(localUrl)) {
                view.status = error || qsTr("No local image is available.")
                return
            }
            view.mime = String(mime).toLowerCase()
            view.localUrl = localUrl
        }
    }

    Rectangle { anchors.fill: parent; color: view.surfaceColor }
    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: 8
            Layout.rightMargin: 4
            spacing: 4
            Label {
                Layout.fillWidth: true
                Layout.preferredHeight: 34
                verticalAlignment: Text.AlignVCenter
                objectName: "multimedia-title"
                text: view.displayTitle
                textFormat: Text.PlainText
                elide: Text.ElideRight
                color: view.textColor
                font.weight: Font.DemiBold
            }
            FrameUi.VectorAction {
                id: closeActivity
                objectName: "multimedia-close"
                visible: view.inlineActive || !!String(view.localUrl)
                Layout.preferredHeight: 32
                symbol: "close"; iconColor: view.textColor
                Accessible.name: view.webImage ? qsTr("Close image preview") : qsTr("Close media playback")
                onClicked: {
                    if (view.inlineActive)
                        view.stopInline()
                    else
                        view.reset()
                }
            }
        }

        Item {
            id: body
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.minimumHeight: 0
            clip: true

            Image {
                id: youtubeThumbnail
                objectName: "multimedia-youtube-preview"
                anchors.fill: parent
                visible: view.youTube && !view.inlineActive && !!String(view.youtubePreview)
                source: visible ? view.youtubePreview : ""
                asynchronous: true
                cache: false
                fillMode: Image.PreserveAspectFit
            }

            Loader {
                id: desktopPlayer
                anchors.fill: parent
                active: view.inlineActive && view.desktopPlayerVideo !== ""
                onStatusChanged: if (status === Loader.Error) {
                    Qt.callLater(() => {
                        view.stopInline()
                        view.status = qsTr("Desktop inline playback is unavailable on this build.")
                    })
                }
                Connections {
                    target: desktopPlayer.item
                    ignoreUnknownSignals: true
                    function onPlayerState(state, message) {
                        if (state === "error") {
                            view.stopInline()
                            view.status = message
                        } else {
                            view.inlineState = state
                        }
                    }
                }
            }

            Image {
                id: localVideoPoster
                objectName: "multimedia-video-poster"
                anchors.fill: parent
                visible: view.video && !String(view.localUrl) && !!String(view.videoPoster)
                source: visible ? view.videoPoster : ""
                asynchronous: true
                fillMode: Image.PreserveAspectFit
            }

            Item {
                id: thumbnailAction
                objectName: "multimedia-thumbnail-action"
                anchors.centerIn: parent
                width: view.youTube ? youtubeThumbnail.paintedWidth : localVideoPoster.paintedWidth
                height: view.youTube ? youtubeThumbnail.paintedHeight : localVideoPoster.paintedHeight
                visible: view.cleanVideoPreview
                activeFocusOnTab: true
                Accessible.role: Accessible.Button
                Accessible.name: view.youTube && !view.youtubeInlineSupported
                    ? qsTr("Open %1 on YouTube").arg(view.displayTitle)
                    : qsTr("Play %1").arg(view.displayTitle)
                Accessible.focusable: true
                Accessible.onPressAction: view.start()
                Keys.onSpacePressed: view.start()
                Keys.onReturnPressed: view.start()
                Keys.onEnterPressed: view.start()
                TapHandler {
                    gesturePolicy: TapHandler.DragThreshold
                    onTapped: view.start()
                }
                HoverHandler { cursorShape: Qt.PointingHandCursor }
                Rectangle {
                    anchors.fill: parent
                    visible: thumbnailAction.activeFocus
                    color: "transparent"
                    border.color: view.accentColor
                    border.width: 2
                }
            }

            Loader {
                id: player
                anchors.fill: parent
                onStatusChanged: {
                    if (status === Loader.Error)
                        view.status = qsTr("Inline playback isn’t available on this build.")
                }
            }

            Image {
                id: stillImage
                anchors.fill: parent
                visible: view.webImage && view.mime !== "image/gif" && !!String(view.localUrl)
                source: visible ? view.localUrl : ""
                asynchronous: true
                cache: false
                fillMode: Image.PreserveAspectFit
                onStatusChanged: if (status === Image.Error) view.status = qsTr("Could not decode the image.")
            }
            AnimatedImage {
                id: gifImage
                anchors.fill: parent
                visible: view.webImage && view.mime === "image/gif" && !!String(view.localUrl)
                source: visible ? view.localUrl : ""
                asynchronous: true
                cache: false
                fillMode: Image.PreserveAspectFit
                playing: visible
                paused: !view.gifPlaying
                onStatusChanged: if (status === AnimatedImage.Error) view.status = qsTr("Could not decode the GIF.")
            }

            ColumnLayout {
                anchors.centerIn: parent
                width: Math.max(0, body.width - 16)
                visible: !view.cleanVideoPreview && !view.inlineActive && player.status !== Loader.Ready &&
                         stillImage.status !== Image.Ready && gifImage.status !== AnimatedImage.Ready
                spacing: 4
                Label {
                    Layout.fillWidth: true
                    visible: text !== ""
                    horizontalAlignment: Text.AlignHCenter
                    text: view.status || (view.loading ? qsTr("Loading…") :
                        view.youTube && !view.youtubeInlineSupported && youtubeThumbnail.status !== Image.Ready ?
                            qsTr("Opens in your browser") :
                        view.webImage ? view.sourceHost || qsTr("External image") : "")
                    textFormat: Text.PlainText
                    color: view.textColor
                    wrapMode: Text.Wrap
                    maximumLineCount: 2
                    elide: Text.ElideRight
                }
                Button {
                    id: primary
                    objectName: "multimedia-activate"
                    Layout.alignment: Qt.AlignHCenter
                    visible: view.youTube || !String(view.localUrl)
                    enabled: !view.loading
                    text: view.youTube ? (view.youtubeInlineSupported ? qsTr("Play here") : qsTr("Open YouTube")) :
                          view.webImage ? qsTr("Load image") : qsTr("Play")
                    onClicked: view.start()
                }
                BusyIndicator {
                    Layout.alignment: Qt.AlignHCenter
                    Layout.preferredWidth: 24
                    Layout.preferredHeight: 24
                    visible: view.loading || player.status === Loader.Loading ||
                             stillImage.status === Image.Loading || gifImage.status === AnimatedImage.Loading
                    running: visible
                }
            }
        }

        RowLayout {
            id: youtubeFooter
            Layout.fillWidth: true
            Layout.leftMargin: 4
            Layout.rightMargin: 4
            Layout.minimumHeight: 34
            Layout.preferredHeight: 34
            Layout.maximumHeight: 34
            spacing: 2
            visible: !view.cleanVideoPreview && view.youTube && (view.youtubeInlineSupported ||
                         (view.youtubePreviewSupported && !view.inlineActive &&
                          !view.youtubeTitle && !String(view.youtubePreview)))

            Item { Layout.fillWidth: true }
            ToolButton {
                id: previewFallback
                objectName: "multimedia-youtube-load-preview"
                visible: view.youTube && view.youtubePreviewSupported && !view.inlineActive &&
                         !view.youtubeTitle && !String(view.youtubePreview)
                enabled: !view.previewLoading
                text: view.previewLoading ? (view.width < 235 ? qsTr("Loading…") : qsTr("Loading preview…")) :
                      qsTr("Load preview")
                onClicked: view.requestPreview(true)
            }
            FrameUi.VectorAction {
                id: browserFallback
                objectName: "multimedia-youtube-browser"
                visible: view.youTube && view.youtubeInlineSupported
                symbol: "external"
                iconColor: view.textColor
                caption: view.width < 235 ? "" : qsTr("Open in browser")
                Accessible.name: qsTr("Open in browser")
                ToolTip.visible: hovered && view.width < 235
                ToolTip.text: Accessible.name
                onClicked: view.openInBrowser()
            }
        }

        ToolButton {
            id: animationControl
            objectName: "multimedia-gif-toggle"
            Layout.alignment: Qt.AlignHCenter
            Layout.preferredHeight: 36
            visible: gifImage.status === AnimatedImage.Ready
            text: view.gifPlaying ? qsTr("Pause GIF") : qsTr("Play GIF")
            onClicked: view.gifPlaying = !view.gifPlaying
        }
    }
}
