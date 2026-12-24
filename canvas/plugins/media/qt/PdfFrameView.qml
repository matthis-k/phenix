pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../../frame-ui/qt" as FrameUi

Item {
    id: view
    required property var frame
    required property var services
    property color surfaceColor: "#25263a"
    property color textColor: "#cdd6f4"
    property color accentColor: "#89b4fa"
    property color inkColor: "#34568a"
    property real inkWidth: 0.006

    readonly property string frameId: String(frame ? frame.id : "")
    readonly property int page: frame ? Number(frame.page) : 0
    readonly property int pageCount: frame ? Number(frame.page_count) : 0
    readonly property int firstPage: frame && frame.range ? Number(frame.range[0]) : 0
    readonly property int lastPage: frame && frame.range ? Number(frame.range[1]) : pageCount - 1
    readonly property bool editable: !!(frame && frame.editable)
    readonly property bool textSupported: !!(services && services.pdfTextSupported)
    property string mode: "" // Canvas input passes through unless Select or Ink is active.
    property string loadMessage: ""
    property string searchMessage: ""
    property string selectionMessage: ""
    property string pendingSearch: ""
    property string pendingSelection: ""
    property real pageRatio: 0
    property var searchMatches: []
    property int matchIndex: -1
    property var selectionRects: []
    property string selectionText: ""
    property var livePoints: []

    readonly property var pageStrokes: frame && frame.strokes ? frame.strokes : []
    readonly property var inkRgb: [Math.round(inkColor.r * 255), Math.round(inkColor.g * 255), Math.round(inkColor.b * 255)]
    readonly property var activeMatch: matchIndex >= 0 ? searchMatches[matchIndex] : null
    readonly property var searchRects: activeMatch && Number(activeMatch.page) === page ? activeMatch.rects || [] : []
    onPageStrokesChanged: marks.requestPaint()

    // CanvasItem's native tablet event filter calls this before Qt Quick
    // routes the gesture. Do not blanket-exclude the PDF body in browse mode.
    function interceptsCanvasInput(scene) {
        if (!visible)
            return false
        if (actions.opened || rangePopup.opened)
            return true
        if (!contains(mapFromItem(null, scene.x, scene.y)))
            return false
        const hits = item => item.visible && item.contains(item.mapFromItem(null, scene.x, scene.y))
        return hits(toolbar) || hits(searchBar) || hits(modeBar) ||
                (pageInput.enabled && hits(pageInput))
    }

    function changePage(target) {
        if (editable && target >= firstPage && target <= lastPage && target !== page)
            services.updatePdfFrame(frameId, {"page": target})
    }
    function clearSelection() {
        pendingSelection = ""
        selectionRects = []
        selectionText = ""
        selectionMessage = ""
    }
    function refreshPage() {
        clearSelection()
        pageInput.cancelGesture()
        if (!frameId || !services || pageCount <= 0)
            return
        paper.source = ""
        pageRatio = 0
        loadMessage = qsTr("Loading page…")
        services.requestPdfPage(frameId)
    }
    function clearSearch() {
        pendingSearch = ""
        searchMessage = ""
        searchMatches = []
        matchIndex = -1
    }
    function runSearch() {
        const query = findField.text.trim()
        clearSearch()
        if (!query || !textSupported)
            return
        searchMessage = qsTr("Searching…")
        pendingSearch = services.searchPdfFrame(frameId, query)
        if (!pendingSearch)
            searchMessage = qsTr("Could not start PDF search.")
    }
    function showMatch(index) {
        if (searchMatches.length === 0)
            return
        matchIndex = (index + searchMatches.length) % searchMatches.length
        changePage(Number(searchMatches[matchIndex].page))
    }
    function selectRange() {
        rangeStart.text = String(firstPage + 1)
        rangeEnd.text = String(lastPage + 1)
        rangePopup.open()
    }
    function normalized(x, y) {
        return Qt.point(Math.max(0, Math.min(1, x / pageSurface.width)),
                        Math.max(0, Math.min(1, y / pageSurface.height)))
    }
    function setMode(next) {
        mode = mode === next ? "" : next
        clearSelection()
    }

    onModeChanged: pageInput?.cancelGesture()
    onPageChanged: {
        pageInput?.cancelGesture()
        refreshTimer.restart()
    }
    onFrameIdChanged: {
        pageInput?.cancelGesture()
        clearSearch()
        mode = ""
        refreshTimer.restart()
    }
    onFirstPageChanged: clearSearch()
    onLastPageChanged: clearSearch()
    onEditableChanged: if (!editable && mode === "ink") setMode("ink")
    onTextSupportedChanged: {
        if (!textSupported) {
            clearSearch()
            if (mode === "select") setMode("select")
        }
    }
    Component.onCompleted: refreshTimer.restart()
    Timer {
        id: refreshTimer
        interval: 0
        onTriggered: view.refreshPage()
    }

    Connections {
        target: view.services
        function onPdfPageReady(id, page, result) {
            if (String(id) !== view.frameId || Number(page) !== view.page)
                return
            const width = Number(result.point_width)
            const height = Number(result.point_height)
            if (result.ok && width > 0 && height > 0 && result.image) {
                view.pageRatio = width / height
                paper.source = result.image
                view.loadMessage = ""
            } else {
                view.loadMessage = result.error || qsTr("Could not display this page.")
            }
        }
        function onPdfSearchReady(id, query, request, result) {
            if (String(id) !== view.frameId || !view.pendingSearch ||
                    request !== view.pendingSearch || query !== findField.text.trim())
                return
            view.pendingSearch = ""
            view.searchMatches = result.ok ? (result.matches || []).filter(m =>
                Number(m.page) >= view.firstPage && Number(m.page) <= view.lastPage &&
                (view.editable || Number(m.page) === view.page)) : []
            if (!result.ok) {
                view.searchMessage = result.error || qsTr("Search is unavailable.")
                return
            }
            if (!view.searchMatches.length) {
                view.searchMessage = view.editable ? qsTr("No matches.") : qsTr("No matches on this page.")
                return
            }
            view.searchMessage = ""
            const nearby = view.searchMatches.findIndex(m => Number(m.page) >= view.page)
            view.showMatch(nearby < 0 ? 0 : nearby)
        }
        function onPdfSelectionReady(id, page, request, result) {
            if (String(id) !== view.frameId || Number(page) !== view.page ||
                    !view.pendingSelection || request !== view.pendingSelection || view.mode !== "select")
                return
            view.pendingSelection = ""
            view.selectionText = result.ok ? result.text || "" : ""
            view.selectionRects = result.ok ? result.rects || [] : []
            view.selectionMessage = result.ok ? (view.selectionText ? "" : qsTr("No text selected."))
                                             : result.error || qsTr("Text selection is unavailable.")
        }
    }

    clip: true
    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        Rectangle {
            id: toolbar
            Layout.fillWidth: true
            implicitHeight: 48
            color: view.surfaceColor
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 4
                anchors.rightMargin: 4
                spacing: 1

                FrameUi.VectorAction {
                    objectName: "pdf-frame-previous"
                    symbol: "left"; iconColor: view.textColor
                    Accessible.name: qsTr("Previous PDF page")
                    enabled: view.editable && view.page > view.firstPage
                    onClicked: view.changePage(view.page - 1)
                }
                Label {
                    Layout.fillWidth: true
                    color: view.textColor
                    text: view.pageCount ? qsTr("%1 / %2").arg(view.page + 1).arg(view.pageCount) : qsTr("PDF")
                    horizontalAlignment: Text.AlignHCenter
                    elide: Text.ElideRight
                }
                FrameUi.VectorAction {
                    objectName: "pdf-frame-next"
                    symbol: "right"; iconColor: view.textColor
                    Accessible.name: qsTr("Next PDF page")
                    enabled: view.editable && view.page < view.lastPage
                    onClicked: view.changePage(view.page + 1)
                }
                FrameUi.VectorAction {
                    id: moreButton
                    objectName: "pdf-frame-menu"
                    symbol: "more"; iconColor: view.textColor
                    Accessible.name: qsTr("PDF frame options")
                    onClicked: actions.open()
                    Menu {
                        id: actions
                        x: moreButton.width - width
                        y: moreButton.height
                        width: 252
                        padding: 4
                        background: Rectangle {
                            color: view.surfaceColor
                            border.color: Qt.rgba(view.textColor.r, view.textColor.g, view.textColor.b, 0.3)
                            radius: 8
                        }
                        MenuItem {
                            text: view.frame && view.frame.range ? qsTr("Page range…") + " (" + (view.firstPage + 1) + "–" + (view.lastPage + 1) + ")" : qsTr("Page range…")
                            enabled: view.editable && view.pageCount > 0
                            onTriggered: view.selectRange()
                        }
                        MenuItem {
                            text: qsTr("Find text")
                            enabled: view.textSupported
                            onTriggered: {
                                searchBar.visible = !searchBar.visible
                                if (searchBar.visible) findField.forceActiveFocus()
                                else view.clearSearch()
                            }
                        }
                        MenuItem {
                            text: qsTr("Select text")
                            enabled: view.textSupported
                            checkable: true
                            checked: view.mode === "select"
                            onTriggered: view.setMode("select")
                        }
                        MenuItem {
                            visible: !view.textSupported
                            height: visible ? implicitHeight : 0
                            text: qsTr("PDF text unavailable on this device")
                            enabled: false
                        }
                        MenuSeparator {}
                        MenuItem {
                            text: qsTr("Annotate")
                            enabled: view.editable
                            checkable: true
                            checked: view.mode === "ink"
                            onTriggered: view.setMode("ink")
                        }
                        MenuItem {
                            text: qsTr("Undo last mark on page")
                            enabled: view.editable && view.pageStrokes.length > 0
                            onTriggered: view.services.updatePdfFrame(view.frameId, {"stroke_page": view.page, "remove_last_stroke": true})
                        }
                        MenuSeparator {}
                        MenuItem {
                            text: qsTr("Save PDF page")
                            enabled: view.pageCount > 0
                            onTriggered: view.services.savePdfDestination(view.frameId)
                        }
                    }
                }
            }
        }

        Rectangle {
            id: searchBar
            visible: false
            Layout.fillWidth: true
            implicitHeight: searchLayout.implicitHeight
            color: view.surfaceColor
            ColumnLayout {
                id: searchLayout
                width: parent.width
                spacing: 0
                RowLayout {
                    Layout.fillWidth: true
                    Layout.leftMargin: 4
                    Layout.rightMargin: 4
                    spacing: 1
                    TextField {
                        id: findField
                        objectName: "pdf-frame-search"
                        Layout.fillWidth: true
                        Layout.minimumWidth: 24
                        placeholderText: qsTr("Find in PDF")
                        selectByMouse: true
                        onTextEdited: view.clearSearch()
                        onAccepted: view.runSearch()
                    }
                    FrameUi.VectorAction {
                        symbol: "search"; iconColor: view.textColor
                        Accessible.name: qsTr("Search")
                        enabled: findField.text.trim().length > 0
                        onClicked: view.runSearch()
                    }
                    FrameUi.VectorAction {
                        symbol: "close"; iconColor: view.textColor
                        Accessible.name: qsTr("Close PDF search")
                        onClicked: {
                            searchBar.visible = false
                            view.clearSearch()
                        }
                    }
                }
                RowLayout {
                    visible: !!view.searchMessage || view.searchMatches.length > 0
                    Layout.fillWidth: true
                    Layout.leftMargin: 8
                    Layout.rightMargin: 4
                    spacing: 1
                    Label {
                        Layout.fillWidth: true
                        color: view.textColor
                        text: view.searchMessage || qsTr("%1 of %2").arg(view.matchIndex + 1).arg(view.searchMatches.length)
                        elide: Text.ElideRight
                    }
                    FrameUi.VectorAction {
                        visible: view.searchMatches.length > 1
                        symbol: "up"; iconColor: view.textColor
                        Accessible.name: qsTr("Previous match")
                        onClicked: view.showMatch(view.matchIndex - 1)
                    }
                    FrameUi.VectorAction {
                        visible: view.searchMatches.length > 1
                        symbol: "down"; iconColor: view.textColor
                        Accessible.name: qsTr("Next match")
                        onClicked: view.showMatch(view.matchIndex + 1)
                    }
                }
            }
        }

        Item {
            id: body
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.minimumHeight: 0
            clip: true

            Rectangle { anchors.fill: parent; color: view.surfaceColor; opacity: 0.82 }
            Label {
                anchors.centerIn: parent
                width: Math.max(0, parent.width - 16)
                visible: text.length > 0
                text: view.loadMessage || (paper.status === Image.Error ? qsTr("Could not decode this page.") : "")
                color: view.textColor
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
            }

            Item {
                id: pageSurface
                anchors.centerIn: parent
                width: view.pageRatio > 0 ? Math.min(body.width, body.height * view.pageRatio) : 0
                height: view.pageRatio > 0 ? width / view.pageRatio : 0
                clip: true
                Image {
                    id: paper
                    anchors.fill: parent
                    cache: false
                    fillMode: Image.Stretch
                }
                Repeater {
                    model: view.searchRects.concat(view.selectionRects)
                    delegate: Rectangle {
                        required property var modelData
                        required property int index
                        x: modelData[0] * pageSurface.width
                        y: modelData[1] * pageSurface.height
                        width: modelData[2] * pageSurface.width
                        height: modelData[3] * pageSurface.height
                        color: index < view.searchRects.length ? "#66fab387" :
                               Qt.rgba(view.accentColor.r, view.accentColor.g, view.accentColor.b, 0.4)
                    }
                }
                Canvas {
                    id: marks
                    anchors.fill: parent
                    onWidthChanged: requestPaint()
                    onHeightChanged: requestPaint()
                    function drawStroke(ctx, s) {
                        const pts = s.points || []
                        const color = s.color || view.inkRgb
                        const brush = Qt.rgba(color[0] / 255, color[1] / 255, color[2] / 255, 1)
                        if (!pts.length)
                            return
                        ctx.beginPath()
                        ctx.lineWidth = Math.max(0.5, (Number(s.width) || 0.006) * Math.min(width, height))
                        ctx.lineCap = "round"
                        ctx.lineJoin = "round"
                        if (pts.length === 1) {
                            ctx.fillStyle = brush
                            ctx.arc(pts[0][0]*width, pts[0][1]*height, ctx.lineWidth/2, 0, 2*Math.PI)
                            ctx.fill()
                            return
                        }
                        ctx.strokeStyle = brush
                        ctx.moveTo(pts[0][0]*width, pts[0][1]*height)
                        for (let i = 1; i < pts.length; ++i)
                            ctx.lineTo(pts[i][0]*width, pts[i][1]*height)
                        ctx.stroke()
                    }
                    onPaint: {
                        const ctx = getContext("2d")
                        ctx.clearRect(0, 0, width, height)
                        for (const stroke of view.pageStrokes)
                            drawStroke(ctx, stroke)
                        if (view.livePoints.length)
                            drawStroke(ctx, {"points": view.livePoints, "color": view.inkRgb, "width": view.inkWidth})
                    }
                }
                MouseArea {
                    id: pageInput
                    objectName: "pdf-frame-page-input"
                    anchors.fill: parent
                    enabled: paper.status === Image.Ready && ((view.mode === "ink" && view.editable) ||
                                                               (view.mode === "select" && view.textSupported))
                    acceptedButtons: Qt.LeftButton
                    preventStealing: true
                    cursorShape: view.mode === "select" ? Qt.IBeamCursor : Qt.CrossCursor
                    property point pressStart
                    property int pressPage: -1
                    property bool leftPage: false
                    function cancelGesture() {
                        pressPage = -1
                        view.livePoints = []
                        marks.requestPaint()
                    }
                    function appendInkPosition(x, y) {
                        if (leftPage)
                            return
                        const u = x / width
                        const v = y / height
                        if (u >= 0 && u <= 1 && v >= 0 && v <= 1) {
                            appendPoint(Qt.point(u, v))
                            return
                        }
                        // Stop at the first page edge. Clamping successive
                        // outside positions would paint along the border.
                        leftPage = true
                        const pts = view.livePoints
                        if (!pts.length)
                            return
                        const p = pts[pts.length - 1]
                        let t = 1
                        if (u < 0 || u > 1)
                            t = Math.min(t, ((u < 0 ? 0 : 1) - p[0]) / (u - p[0]))
                        if (v < 0 || v > 1)
                            t = Math.min(t, ((v < 0 ? 0 : 1) - p[1]) / (v - p[1]))
                        appendPoint(view.normalized(width * (p[0] + t * (u - p[0])),
                                                    height * (p[1] + t * (v - p[1]))))
                    }
                    function appendPoint(p) {
                        const pts = view.livePoints
                        if (pts.length >= 2048)
                            return
                        const last = pts.length ? pts[pts.length - 1] : null
                        if (!last || Math.abs(last[0] - p.x) + Math.abs(last[1] - p.y) > 0.001) {
                            pts.push([p.x, p.y])
                            marks.requestPaint()
                        }
                    }
                    onPressed: function(mouse) {
                        if (view.mode === "select" && view.pendingSelection) {
                            pressPage = -1
                            return
                        }
                        pressStart = view.normalized(mouse.x, mouse.y)
                        leftPage = false
                        pressPage = view.page
                        if (view.mode === "ink") {
                            view.livePoints = []
                            appendPoint(pressStart)
                        } else {
                            view.clearSelection()
                        }
                    }
                    onPositionChanged: function(mouse) {
                        if (pressed && view.mode === "ink" && pressPage === view.page)
                            appendInkPosition(mouse.x, mouse.y)
                    }
                    onReleased: function(mouse) {
                        if (pressPage !== view.page)
                            return
                        pressPage = -1
                        const end = view.normalized(mouse.x, mouse.y)
                        if (view.mode === "ink") {
                            appendInkPosition(mouse.x, mouse.y)
                            const pts = view.livePoints
                            view.livePoints = []
                            if (pts.length && view.services.updatePdfFrame(view.frameId, {"stroke_page": view.page, "stroke": {
                                "points": pts, "color": view.inkRgb, "width": view.inkWidth
                            }}) === false)
                                view.selectionMessage = qsTr("Could not save this mark.")
                            else
                                view.selectionMessage = ""
                            marks.requestPaint()
                        } else if (view.mode === "select") {
                            view.selectionMessage = qsTr("Selecting…")
                            view.pendingSelection = view.services.selectPdfFrame(view.frameId, pressStart, end)
                            if (!view.pendingSelection)
                                view.selectionMessage = qsTr("Could not start text selection.")
                        }
                    }
                    onCanceled: cancelGesture()
                }
            }
        }

        Rectangle {
            id: modeBar
            visible: view.mode !== ""
            Layout.fillWidth: true
            implicitHeight: modeActions.implicitHeight
            color: view.surfaceColor
            RowLayout {
                id: modeActions
                width: parent.width
                spacing: 1
                Label {
                    Layout.fillWidth: true
                    Layout.leftMargin: 8
                    color: view.textColor
                    text: view.selectionMessage || (view.mode === "ink" ? qsTr("Annotating this page") :
                            (view.selectionText ? qsTr("Text selected") : qsTr("Drag across text")))
                    elide: Text.ElideRight
                    ToolTip.visible: statusHover.hovered && text !== ""
                    ToolTip.text: text
                    HoverHandler { id: statusHover }
                }
                ToolButton {
                    visible: view.mode === "select" && view.selectionText !== ""
                    text: qsTr("Copy")
                    onClicked: view.services.copyPdfText(view.selectionText)
                }
                ToolButton {
                    text: qsTr("Done")
                    onClicked: view.setMode(view.mode)
                }
            }
        }
    }

    Dialog {
        id: rangePopup
        title: qsTr("PDF page range")
        anchors.centerIn: Overlay.overlay
        standardButtons: Dialog.Cancel
        modal: true
        background: Rectangle {
            color: view.surfaceColor
            border.color: Qt.rgba(view.textColor.r, view.textColor.g, view.textColor.b, 0.3)
            radius: 8
        }
        closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
        contentItem: ColumnLayout {
            spacing: 8
            RowLayout {
                Label { text: qsTr("First") }
                TextField {
                    id: rangeStart
                    Layout.preferredWidth: 72
                    inputMethodHints: Qt.ImhDigitsOnly
                    selectByMouse: true
                    validator: IntValidator { bottom: 1; top: Math.max(1, view.pageCount) }
                }
                Label { text: qsTr("Last") }
                TextField {
                    id: rangeEnd
                    Layout.preferredWidth: 72
                    inputMethodHints: Qt.ImhDigitsOnly
                    selectByMouse: true
                    validator: IntValidator { bottom: 1; top: Math.max(1, view.pageCount) }
                }
            }
            RowLayout {
                Layout.alignment: Qt.AlignRight
                Button {
                    text: qsTr("All pages")
                    onClicked: {
                        view.services.updatePdfFrame(view.frameId, {"range": null})
                        rangePopup.close()
                    }
                }
                Button {
                    text: qsTr("Apply")
                    enabled: rangeStart.acceptableInput && rangeEnd.acceptableInput &&
                             Number(rangeStart.text) <= Number(rangeEnd.text)
                    onClicked: {
                        view.services.updatePdfFrame(view.frameId, {"range": [Number(rangeStart.text) - 1, Number(rangeEnd.text) - 1]})
                        rangePopup.close()
                    }
                }
            }
        }
    }
}
