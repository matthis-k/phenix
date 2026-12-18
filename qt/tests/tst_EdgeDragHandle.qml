import QtQuick
import QtTest
import Phenix.Ui as Ui

Rectangle {
    id: scene
    width: 200
    height: 200
    color: "transparent"

    Ui.EdgeDragHandle {
        id: handle
        x: 50
        y: 50
        surfaceColor: "#505050"
        activeColor: "#ff8800"
    }

    SignalSpy { id: started; target: handle; signalName: "dragStarted" }
    SignalSpy { id: moved; target: handle; signalName: "dragMoved" }
    SignalSpy { id: finished; target: handle; signalName: "dragFinished" }

    TestCase {
        name: "EdgeDragHandle"
        when: windowShown

        function init() {
            handle.direction = Qt.LeftArrow
            handle.edgeAlignment = Qt.AlignLeft
            handle.highlighted = false
            handle.dragEnabled = true
            handle.horizontalDrag = true
            handle.verticalDrag = false
            started.clear()
            moved.clear()
            finished.clear()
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
            const handler = findChild(handle, "edgeDragHandler")
            verify(handler)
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
            handle.horizontalDrag = false
            handle.verticalDrag = true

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
            const handler = findChild(handle, "edgeDragHandler")
            verify(handler)
            handle.dragEnabled = false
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
            compare(handle.dragging, false)
        }
    }
}
