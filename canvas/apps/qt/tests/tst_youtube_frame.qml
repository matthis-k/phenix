import QtQuick
import QtTest
import "../../../plugins/media/qt" as CanvasUi

Item {
    width: 460
    height: 360
    QtObject {
        id: service
        property bool youTubeInlineSupported: true
        property int metadataRequests: 0
        property int explicitFetches: 0
        property int starts: 0
        property int stops: 0
        property int moves: 0
        property int opens: 0
        property rect geometry
        signal youTubePreviewReady(string id, string title, url preview, string error)
        signal youTubeInlineStatus(string id, string state, string error)
        function requestYouTubePreview(id, fetch) {
            metadataRequests++
            if (fetch)
                explicitFetches++
            if (id === "25" || fetch)
                Qt.callLater(() => youTubePreviewReady(id, "Cached demonstration title",
                    Qt.resolvedUrl("fixtures/multimedia-test.gif"), ""))
            return true
        }
        function startYouTubeInline(id, rect) {
            starts++
            geometry = rect
            youTubeInlineStatus(id, "loading", "")
            return true
        }
        function updateYouTubeInlineGeometry(id, rect) {
            moves++
            geometry = rect
            return true
        }
        function stopYouTubeInline(id) {
            stops++
            youTubeInlineStatus(id, "closed", "")
        }
        function openMultimediaExternal(id) {
            opens++
            return true
        }
    }

    CanvasUi.MultimediaFrameView {
        id: card
        services: service
        width: 420
        height: 320
        frame: ({id: "25", kind: "youtube", label: "Initial title", video_id: "aaabbccddff"})
    }
    TestCase {
        name: "YouTubeFrame"
        when: windowShown
        function test_previewAndInlineSafety() {
            tryCompare(findChild(card, "multimedia-title"), "text", "Cached demonstration title")
            const thumbnail = findChild(card, "multimedia-youtube-preview")
            tryCompare(thumbnail, "status", Image.Ready)
            compare(service.metadataRequests, 1)
            compare(service.explicitFetches, 0)
            compare(service.starts, 0)
            compare(service.opens, 0)
            service.youTubePreviewReady("unrelated", "Wrong title", "https://example.net/tracker", "")
            compare(card.youtubeTitle, "Cached demonstration title")

            const play = findChild(card, "multimedia-activate")
            const previewAction = findChild(card, "multimedia-thumbnail-action")
            tryCompare(previewAction,"visible",true)
            verify(!play.visible)
            verify(!findChild(card, "multimedia-youtube-browser").visible)
            mouseClick(previewAction)
            compare(service.starts, 1)
            verify(service.geometry.width >= 200 && service.geometry.height >= 200)
            verify(service.geometry.y > 0)  // Keep the Qt header above the player.
            verify(service.geometry.y + service.geometry.height < card.height)  // Browser fallback below.
            compare(card.inlineState, "loading")
            service.youTubeInlineStatus("25", "playing", "")
            compare(card.inlineState, "playing")

            card.x = 4
            tryCompare(service, "moves", 1)
            compare(service.geometry.x, 4)
            card.rotation = 3
            tryCompare(service, "stops", 1)
            verify(!card.inlineActive)
            card.rotation = 0

            card.width = 190
            mouseClick(previewAction.visible ? previewAction : play)
            compare(service.starts, 1)  // Smaller than the official player minimum.
            card.width = 420
            tryVerify(() => card.inlineGeometry().width >= 200)
            mouseClick(previewAction.visible ? previewAction : play)
            compare(service.starts, 2)
            card.allowInlinePlayer = false
            compare(service.stops, 2)
            verify(!card.inlineActive)

            service.youTubeInlineSupported = false
            tryCompare(previewAction,"visible",true)
            previewAction.forceActiveFocus()
            keyClick(Qt.Key_Return)
            compare(service.opens, 1)

            card.frame = ({id: "26", kind: "youtube", label: "No cached preview", video_id: "aaabbccddff"})
            tryCompare(service, "metadataRequests", 2)
            compare(service.explicitFetches, 0)
            compare(card.youtubeTitle, "")
            const load = findChild(card, "multimedia-youtube-load-preview")
            verify(load.visible)
            mouseClick(load)
            tryCompare(service, "explicitFetches", 1)
            tryCompare(card, "youtubeTitle", "Cached demonstration title")
            verify(!load.visible)
            compare(service.starts, 2)
        }
    }
}
