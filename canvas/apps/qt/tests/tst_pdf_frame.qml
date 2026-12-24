import QtQuick
import QtTest
import "../../../plugins/media/qt" as CanvasUi

Item {
    width: 400
    height: 440
    QtObject {
        id: service
        property bool pdfTextSupported: true
        property var lastUpdate
        property int requested: -1
        property bool deferSelections: false
        property var selections: []
        property int selectionSequence: 0
        property bool deferSearches: false
        property var searches: []
        signal pdfPageReady(string id, int page, var result)
        signal pdfSearchReady(string id, string query, string request, var result)
        signal pdfSelectionReady(string id, int page, string request, var result)
        function requestPdfPage(id) {
            requested = frameView.page
            // A 4x4 opaque white PNG embedded here to keep the Qt test self-contained.
            pdfPageReady(id, requested, {
                ok: true, point_width: 150, point_height: 200,
                image: "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAQAAAAECAIAAAAmkwkpAAAAD0lEQVR4nGP4jwQYiOMAANuQL9FuRbCyAAAAAElFTkSuQmCC"
            })
        }
        function updatePdfFrame(id, update) {
            lastUpdate = update
            if (update.page !== undefined)
                frameView.frame = Object.assign({}, frameView.frame, {page:update.page})
            return true
        }
        function selectPdfFrame(id, from, to) {
            lastUpdate = {from:from,to:to}
            const page = frameView.page, request = String(++selectionSequence)
            if (deferSelections) selections = selections.concat([{id:id,page:page,request:request}])
            else Qt.callLater(() => pdfSelectionReady(id, page, request, {ok:true,text:"PDF text",rects:[[0.1,0.2,0.5,0.05]]}))
            return request
        }
        function searchPdfFrame(id, query) {
            if (query.length > 256) return ""
            const request = String(++selectionSequence)
            if (deferSearches) searches = searches.concat([{id:id,query:query,request:request}])
            else Qt.callLater(() => pdfSearchReady(id, query, request, {ok:true,matches:[{page:2,text:"matches",rects:[[0.2,0.2,0.5,0.05]]}]}))
            return request
        }
    }

    CanvasUi.PdfFrameView {
        id: frameView
        anchors.fill: parent
        services: service
        frame: ({id:"25",editable:true,page_count:5,page:0,strokes:[]})
    }
    TestCase {
        name: "PdfFrame"
        when: windowShown
        function test_holdCannotChangeMode_data() {
            return [{tag:"ink to select", start:"ink", end:"select"},
                    {tag:"select to ink", start:"select", end:"ink"}]
        }
        function test_holdCannotChangeMode(row) {
            tryCompare(service, "requested", 0)
            frameView.setMode(row.start)
            const input = findChild(frameView, "pdf-frame-page-input")
            tryCompare(input, "enabled", true)
            mousePress(input, 100, 100)
            mouseMove(input, 120, 120)
            frameView.setMode(row.end)
            mouseMove(input, 140, 140)
            mouseRelease(input, 155, 155)
            compare(frameView.livePoints.length, 0)
            compare(service.lastUpdate, null, "must not dispatch an action in the new mode")
            compare(frameView.selectionText, "")
        }
        function test_roundTripCannotResurrectPressedGesture_data() {
            return [{tag:"change mode and back", change:function() {
                        frameView.setMode("select")
                        frameView.setMode("ink")
                    }},
                    {tag:"change page and back", change:function() {
                        frameView.changePage(1)
                        frameView.changePage(0)
                    }}]
        }
        function test_roundTripCannotResurrectPressedGesture(row) {
            tryCompare(service, "requested", 0)
            frameView.setMode("ink")
            const input = findChild(frameView, "pdf-frame-page-input")
            tryCompare(input, "enabled", true)
            mousePress(input, 100, 100)
            mouseMove(input, 120, 120)
            row.change()
            service.lastUpdate = null
            mouseMove(input, 140, 140)
            mouseRelease(input, 155, 155)
            compare(service.lastUpdate, null, "must require a fresh press")
            compare(frameView.livePoints.length, 0)
        }
        function test_oldSelectionCannotReplaceNewSelection() {
            tryCompare(service, "requested", 0)
            service.deferSelections = true
            frameView.setMode("select")
            const input = findChild(frameView, "pdf-frame-page-input")
            tryCompare(input, "enabled", true)
            mousePress(input, 100, 100)
            mouseRelease(input, 155, 155)
            compare(service.selections.length, 1)
            frameView.setMode("ink")
            frameView.setMode("select")
            mousePress(input, 170, 170)
            mouseRelease(input, 195, 195)
            compare(service.selections.length, 2)
            const stale=service.selections[0], newest=service.selections[1]
            service.pdfSelectionReady(stale.id, stale.page, stale.request, {ok:true,text:"Abandoned"})
            compare(frameView.selectionText, "")
            service.pdfSelectionReady(newest.id, newest.page, newest.request, {ok:true,text:"Current"})
            compare(frameView.selectionText, "Current")
        }
        function test_sameQueryCannotAdoptStaleSearch() {
            tryCompare(service, "requested", 0)
            service.deferSearches = true
            const findField = findChild(frameView, "pdf-frame-search")
            findField.text = "same term"
            frameView.runSearch()
            frameView.runSearch()
            compare(service.searches.length, 2)
            const stale=service.searches[0], newest=service.searches[1]
            service.pdfSearchReady(stale.id, stale.query, stale.request, {ok:true,matches:[{page:1,text:"Abandoned"}]})
            compare(frameView.page, 0)
            service.pdfSearchReady(newest.id, newest.query, newest.request, {ok:true,matches:[{page:2,text:"Current"}]})
            tryCompare(service, "requested", 2)
        }
        function test_rejectedSearchIsNotLeftLoading() {
            const findField = findChild(frameView, "pdf-frame-search")
            findField.text = "a".repeat(257)
            frameView.runSearch()
            compare(frameView.pendingSearch, "")
            verify(frameView.searchMessage.length > 0)
            verify(frameView.searchMessage !== "Searching…")
        }
        function init() {
            if (frameView.mode) frameView.setMode(frameView.mode)
            frameView.changePage(0)
            service.lastUpdate = null
            service.deferSelections = false
            service.selections = []
            service.deferSearches = false
            service.searches = []
        }
        function test_navigationAndCapture() {
            tryCompare(service, "requested", 0)
            verify(frameView.interceptsCanvasInput(Qt.point(180, 18)))
            verify(!frameView.interceptsCanvasInput(Qt.point(200, 200)))
            mouseClick(findChild(frameView, "pdf-frame-next"))
            tryCompare(service, "requested", 1)
            compare(frameView.page, 1)
            frameView.setMode("ink")
            const input = findChild(frameView, "pdf-frame-page-input")
            tryCompare(input, "enabled", true)
            verify(frameView.interceptsCanvasInput(Qt.point(200, 200)))
            mousePress(input, 100, 100)
            mouseMove(input, 120, 120)
            mouseMove(input, input.width + 12, 132)
            mouseRelease(input, input.width + 16, 138)
            const mark = service.lastUpdate.stroke
            compare(service.lastUpdate.stroke_page, 1)
            verify(mark.points.length >= 2)
            verify(mark.color[2] > 100)
            compare(mark.points[mark.points.length - 1][0], 1)
            frameView.setMode("select")
            mousePress(input, 100, 100)
            mouseMove(input, 120, 120)
            mouseRelease(input, 140, 140)
            tryCompare(frameView, "selectionText", "PDF text")
            const findField = findChild(frameView, "pdf-frame-search")
            findField.text = "matches"
            frameView.runSearch()
            tryCompare(service, "requested", 2)
            compare(frameView.searchRects.length, 1)
            compare(frameView.selectionText, "")
            service.pdfPageReady("25", 1, {ok:false,error:"Stale page failure"})
            compare(frameView.loadMessage, "")
            frameView.selectRange()
            wait(100)
            keyClick(Qt.Key_Escape)
        }
    }
}
