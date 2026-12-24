import QtQuick
import QtQuick.Controls
import QtTest
import Phenix.Ui as Ui

Rectangle {
    id: scene
    width: 200
    height: 200
    color: "transparent"

    property int hostClicks: 0

    Item {
        id: handleHost
        x: 50
        y: 50
        width: handle.implicitWidth
        height: handle.implicitHeight

        Ui.EdgeDragHandle {
            id: handle
            anchors.fill: parent
            surfaceColor: "#505050"
            activeColor: "#ff8800"
        }

        Ui.EdgeDragHandler {
            id: handler
        }
    }

    Button {
        id: host
        x: 120
        y: 50
        width: 44
        height: 44
        padding: 0
        onClicked: scene.hostClicks++
        contentItem: Ui.EdgeDragHandle {}
        Ui.EdgeDragHandler {
            id: hostHandler
        }
    }

    SignalSpy { id: started; target: handler; signalName: "dragStarted" }
    SignalSpy { id: moved; target: handler; signalName: "dragMoved" }
    SignalSpy { id: finished; target: handler; signalName: "dragFinished" }

    TestCase {
        name: "EdgeDragHandle"
        when: windowShown

        function init() {
            handle.direction = Qt.LeftArrow
            handle.edgeAlignment = Qt.AlignLeft
            handle.highlighted = false
            handle.cue = ""
            handle.indicatorObjectName = "edgeDragIndicator"
            handle.markerOffset = 0
            handle.markerRadius = 2
            handleHost.width = Qt.binding(() => handle.implicitWidth)
            handleHost.height = Qt.binding(() => handle.implicitHeight)
            handle.markerWidth = Qt.binding(() => handle.verticalMarker
                ? handle.markerExtent : Math.round(handle.width * 0.62))
            handle.markerHeight = Qt.binding(() => handle.verticalMarker
                ? Math.round(handle.height * 0.62) : handle.markerExtent)
            handler.dragEnabled = true
            handler.horizontalDrag = true
            handler.verticalDrag = false
            started.clear()
            moved.clear()
            finished.clear()
            scene.hostClicks = 0
        }

        function test_markerGeometryAndIndicatorCenter() {
            const grip = findChild(handle, "edgeDragGrip")
            const indicator = findChild(handle, "edgeDragIndicator")
            verify(grip)
            verify(indicator)

            compare(handle.verticalMarker, true)
            compare(grip.width, handle.markerExtent)
            compare(grip.height, Math.round(handle.height * 0.62))
            compare(grip.x, 0)
            compare(grip.y, Math.round((handle.height - grip.height) / 2))
            compare(indicator.x + indicator.width / 2, Math.round(grip.width / 2))
            compare(indicator.y + indicator.height / 2, Math.round(grip.height / 2))

            handle.direction = Qt.UpArrow
            handle.edgeAlignment = Qt.AlignBottom
            compare(handle.verticalMarker, false)
            compare(grip.width, Math.round(handle.width * 0.62))
            compare(grip.height, handle.markerExtent)
            compare(grip.x, Math.round((handle.width - grip.width) / 2))
            compare(grip.y, handle.height - grip.height)
            compare(indicator.x + indicator.width / 2, Math.round(grip.width / 2))
            compare(indicator.y + indicator.height / 2, Math.round(grip.height / 2))
        }

        function test_indicatorRotationFollowsDirection() {
            const indicator = findChild(handle, "edgeDragIndicator")
            verify(indicator)
            compare(indicator.rotation, 0)
            handle.direction = Qt.RightArrow
            compare(indicator.rotation, 180)
            handle.direction = Qt.UpArrow
            compare(indicator.rotation, 90)
            handle.direction = Qt.DownArrow
            compare(indicator.rotation, -90)
        }

        function test_enabledHorizontalDragReportsSceneDeltas() {
            compare(handler.enabled, true)
            compare(handler.xAxis.enabled, true)
            compare(handler.yAxis.enabled, false)

            mousePress(handle, 6, 6, Qt.LeftButton)
            wait(10)
            mouseMove(handle, 26, 6)
            wait(10)
            mouseMove(handle, 46, 6)
            wait(10)
            tryVerify(() => started.count > 0)
            tryVerify(() => moved.count > 0)
            mouseRelease(handle, 46, 6, Qt.LeftButton)
            wait(10)
            tryVerify(() => finished.count > 0)

            const start = started.signalArguments[0]
            compare(start[0], 20)
            compare(start[1], 0)
            const lastMove = moved.signalArguments[moved.count - 1]
            compare(lastMove[0], 40)
            compare(lastMove[1], 0)
            const finish = finished.signalArguments[finished.count - 1]
            compare(finish[0], 40)
            compare(finish[1], 0)
            compare(finish[2], true)
        }

        function test_verticalOnlyDragReportsOnlyVerticalDelta() {
            handle.direction = Qt.UpArrow
            handle.edgeAlignment = Qt.AlignBottom
            handler.horizontalDrag = false
            handler.verticalDrag = true

            mousePress(handle, 6, 6, Qt.LeftButton)
            wait(10)
            mouseMove(handle, 6, 26)
            wait(10)
            mouseMove(handle, 6, 46)
            wait(10)
            tryVerify(() => started.count > 0)
            tryVerify(() => moved.count > 0)
            mouseRelease(handle, 6, 46, Qt.LeftButton)
            wait(10)
            tryVerify(() => finished.count > 0)

            const start = started.signalArguments[0]
            compare(start[0], 0)
            compare(start[1], 20)
            const lastMove = moved.signalArguments[moved.count - 1]
            compare(lastMove[0], 0)
            compare(lastMove[1], 40)
            const finish = finished.signalArguments[finished.count - 1]
            compare(finish[0], 0)
            compare(finish[1], 40)
            compare(finish[2], true)
        }

        function test_disabledDragOwnsNoPointer() {
            handler.dragEnabled = false
            compare(handler.enabled, false)

            mousePress(handle, 6, 6, Qt.LeftButton)
            wait(10)
            mouseMove(handle, 26, 16)
            wait(10)
            mouseMove(handle, 46, 16)
            wait(10)
            mouseRelease(handle, 46, 16, Qt.LeftButton)
            wait(50)
            compare(started.count, 0)
            compare(moved.count, 0)
            compare(finished.count, 0)
            compare(handler.dragging, false)
        }

        function test_siblingHandlerPreservesHostClick() {
            verify(hostHandler)
            mouseClick(host, host.width / 2, host.height / 2)
            compare(scene.hostClicks, 1)
        }

        function test_expandablePillPreservesCanvasGeometryAndCue() {
            handleHost.width = 16
            handleHost.height = 100
            handle.cue = "both"
            handle.markerWidth = 12
            handle.markerHeight = 36
            handle.markerRadius = 6
            handle.markerOffset = 3
            handle.indicatorObjectName = "sidebarStepArrow"
            handle.surfaceColor = "#ff8800"
            compare(handle.pillMarker, true)
            const grip = findChild(handle, "edgeDragGrip")
            const pill = findChild(handle, "sidebarStepArrow")
            verify(grip)
            verify(pill)
            compare(grip.width, 12)
            compare(grip.height, 36)
            compare(grip.radius, 6)
            compare(grip.x, 5)
            compare(grip.y, 32)
            compare(pill.visible, true)

            handle.cue = "none"
            compare(pill.visible, false)
            handle.cue = "left"
            compare(pill.visible, true)
            compare(pill.rotation, 0)

            handle.cue = ""
            compare(handle.pillMarker, false)
            compare(pill.objectName, "")
        }
    }
}
