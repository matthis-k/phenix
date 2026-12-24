pragma ComponentBehavior: Bound
import QtQuick
import QtWebEngine

// Loaded only after Canvas grants an explicit, visible playback session.
WebEngineView {
    id: view
    required property string videoId
    signal playerState(string state, string error)
    property bool stopped: false
    property bool bootstrapPending: false
    property int elapsedChecks: 0
    property string lastState: "loading"
    readonly property string origin: "https://dev.phenix.canvas"
    readonly property string embedPath: "https://www.youtube.com/embed/" + videoId

    objectName: "desktop-youtube-player"
    backgroundColor: "black"
    profile: WebEngineProfile {
        offTheRecord: true
        httpCacheType: WebEngineProfile.MemoryHttpCache
        onDownloadRequested: download => download.cancel()
    }

    settings.playbackRequiresUserGesture: false // Canvas already received Play here.
    settings.javascriptCanOpenWindows: false
    settings.javascriptCanAccessClipboard: false
    settings.javascriptCanPaste: false
    settings.localContentCanAccessFileUrls: false
    settings.localContentCanAccessRemoteUrls: false
    settings.navigateOnDropEnabled: false
    settings.pdfViewerEnabled: false
    settings.screenCaptureEnabled: false
    settings.fullScreenSupportEnabled: false
    settings.errorPageEnabled: false

    function quitWithError(message) {
        if (stopped)
            return
        stopped = true
        Qt.callLater(() => view.playerState("error", message))
    }

    Component.onCompleted: {
        if (!/^[A-Za-z0-9_-]{11}$/.test(videoId)) {
            quitWithError(qsTr("This YouTube link is invalid."))
            return
        }
        // App-owned bootstrap. loadHtml's base URL sets the document origin and
        // lets the iframe send the app identity as its HTTPS Referrer.
        // Never load oEmbed HTML or insert remotely supplied title or markup.
        const params = "?autoplay=1&amp;playsinline=1&amp;fs=0&amp;enablejsapi=1&amp;origin=" +
                       encodeURIComponent(origin)
        const html = '<!doctype html><meta charset="utf-8">' +
            '<meta name="referrer" content="strict-origin-when-cross-origin">' +
            '<meta http-equiv="Content-Security-Policy" content="default-src \'none\'; ' +
            'style-src \'unsafe-inline\'; frame-src https://www.youtube.com; ' +
            'script-src \'nonce-phenix-player\' https://www.youtube.com; base-uri \'none\'; form-action \'none\'">' +
            '<style>html,body,iframe{border:0;margin:0;width:100%;height:100%;overflow:hidden;background:#000}</style>' +
            '<iframe id="player" title="YouTube video" referrerpolicy="strict-origin-when-cross-origin" ' +
            'allow="autoplay; encrypted-media" src="' + embedPath + params + '"></iframe>' +
            '<script nonce="phenix-player">window.phenixPlayerState="loading";' +
            'window.onYouTubeIframeAPIReady=function(){new YT.Player("player",{events:{' +
            'onReady:function(){window.phenixPlayerState="ready"},' +
            'onStateChange:function(e){if(e.data===1)window.phenixPlayerState="playing"},' +
            'onError:function(){window.phenixPlayerState="error"}}})};</script>' +
            '<script src="https://www.youtube.com/iframe_api"></script>'
        bootstrapPending = true
        loadHtml(html, origin + "/")
        statusPoll.start()
    }

    onPermissionRequested: permission => permission.deny()
    onCertificateError: error => error.rejectCertificate()
    onRenderProcessTerminated: quitWithError(qsTr("The YouTube player stopped."))
    onNavigationRequested: request => {
        if (!request.isMainFrame)
            return
        const destination = String(request.url)
        // Qt makes a single data: navigation for loadHtml, with the supplied
        // HTTPS base as the document origin. Permit only that boot navigation.
        if (view.bootstrapPending && destination.startsWith("data:text/html;charset=UTF-8,")) {
            view.bootstrapPending = false
            return
        }
        request.reject()
    }
    onLoadingChanged: load => {
        if (load.status === WebEngineView.LoadFailedStatus)
            view.quitWithError(qsTr("Could not load the YouTube player."))
    }

    Timer {
        id: statusPoll
        interval: 450
        repeat: true
        onTriggered: {
            if (view.stopped) {
                stop()
                return
            }
            if (++view.elapsedChecks > 55 && view.lastState === "loading") {
                view.quitWithError(qsTr("The YouTube player did not respond."))
                return
            }
            view.runJavaScript("window.phenixPlayerState || ''", function(state) {
                if (view.stopped || state === view.lastState)
                    return
                if (state === "error") {
                    view.quitWithError(qsTr("This video isn’t available in the embedded player."))
                } else if (state === "ready" || state === "playing") {
                    view.lastState = state
                    view.playerState(state, "")
                }
            })
        }
    }
}
