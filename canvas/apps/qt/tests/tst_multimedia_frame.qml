import QtQuick
import QtTest
import "../../../plugins/media/qt" as CanvasUi

Item {
    width: 420
    height: 320
    QtObject {
        id: service
        property int clicks: 0
        property int cacheChecks: 0
        property bool cached: false
        property int videoPosterRequests: 0
        property int opens: 0
        property string released: ""
        signal videoPosterReady(string id, url poster)
        signal multimediaPlaybackReady(string id, url localUrl, string error)
        signal webMediaFrameReady(string id, url localUrl, string mime, string error)
        function requestVideoPoster(id) {
            videoPosterRequests++
            videoPosterReady(id, Qt.resolvedUrl("fixtures/multimedia-test.gif"))
        }
        function requestMultimediaPlayback(id) {
            clicks++
            return false
        }
        function requestWebMediaFrame(id, allowNetwork) {
            if (allowNetwork) clicks++
            else cacheChecks++
            if (!cached && !allowNetwork) return false
            cached = true
            Qt.callLater(() => webMediaFrameReady(id, Qt.resolvedUrl("fixtures/multimedia-test.gif"), "image/gif", ""))
            return true
        }
        function releaseMultimediaPlayback(id) { released = id }
        function openMultimediaExternal(id) { opens++; return true }
    }
    CanvasUi.MultimediaFrameView {
        id: frameView
        anchors.fill: parent
        services: service
        frame: ({id:"25",kind:"youtube",label:"Video title",video_id:"aaabbccddff"})
    }
    TestCase {
        name: "MultimediaFrame"
        when: windowShown
        function test_card() {
            const activate = findChild(frameView, "multimedia-activate")
            compare(service.clicks, 0)
            compare(service.opens, 0)
            mouseClick(activate)
            compare(service.opens, 1)
            frameView.frame = ({id:"26",kind:"web_image",url:"https://topsecret:pw@example.net/img?private=yes"})
            compare(frameView.sourceHost, "example.net")
            tryCompare(service, "cacheChecks", 1)
            compare(service.clicks, 0)
            verify(frameView.interceptsCanvasInput(activate.mapToItem(null, 5, 5)))
            verify(!frameView.interceptsCanvasInput(Qt.point(1, 200)))
            mouseClick(activate)
            compare(service.clicks, 1)
            const gif = findChild(frameView, "multimedia-gif-toggle")
            tryCompare(gif, "visible", true)
            compare(frameView.gifPlaying, false)
            mouseClick(gif)
            compare(frameView.gifPlaying, true)
            mouseClick(gif)
            compare(frameView.gifPlaying, false)
            // A card can reappear with a new presentation context (reopen).
            frameView.frame = ({id:"26",kind:"web_image",context:"reopened"})
            tryCompare(service, "cacheChecks", 2)
            tryCompare(gif, "visible", true)
            compare(service.clicks, 1)
            compare(frameView.gifPlaying, false)
            frameView.frame = ({id:"27",kind:"video"})
            service.webMediaFrameReady("26", Qt.resolvedUrl("fixtures/multimedia-test.gif"), "image/gif", "")
            compare(String(frameView.localUrl), "")
            compare(service.clicks, 1)
            tryCompare(service, "videoPosterRequests", 1)
            const poster = findChild(frameView, "multimedia-video-poster")
            tryCompare(poster, "visible", true)
            const thumbnail = findChild(frameView, "multimedia-thumbnail-action")
            tryCompare(thumbnail, "visible", true)
            verify(!activate.visible)
            verify(frameView.interceptsCanvasInput(thumbnail.mapToItem(null, thumbnail.width/2, thumbnail.height/2)))
            compare(String(frameView.localUrl), "") // No playback lease or autoplay.
            mouseDrag(thumbnail, thumbnail.width/2, thumbnail.height/2, 60, 0)
            compare(service.clicks, 1)
            const touch = touchEvent(thumbnail)
            touch.press(0, thumbnail, thumbnail.width/2, thumbnail.height/2).commit()
            touch.release(0, thumbnail, thumbnail.width/2, thumbnail.height/2).commit()
            compare(service.clicks, 2)
            compare(frameView.loading, false)
            compare(String(frameView.localUrl), "")
            compare(frameView.status, "Could not prepare playback.")
        }
    }
}
