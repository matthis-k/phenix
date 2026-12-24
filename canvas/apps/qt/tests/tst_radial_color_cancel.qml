import QtQuick
import QtTest
import ".." as Editor
Item {
    width: 520; height: 520
    Editor.RadialColorPicker {
        id: picker
        anchors.fill: parent
        scaleFactor: 1
        origin: 260
        accent: "#345678"
        panelColor: "#234567"
        innerColor: "#123456"
        selectionColor: "#345678"
        outlineColor: "#456789"
        ink: "#FFFFFF"
    }
    SignalSpy { id: applied; target: picker; signalName: "apply" }
    TestCase {
        name: "RadialColorCancel"; when: windowShown
        function init() {
            picker.enabled = true
            picker.begin([30, 70, 130])
            applied.clear()
        }
        function test_canceledDraft_data() {
            return [
                {tag:"hue", x: 260, y: 90, intoX:430, intoY:260},
                {tag:"shade", x: 210, y: 180, intoX:320, intoY:295}
            ]
        }
        function test_canceledDraft(row) {
            mousePress(picker, row.x, row.y)
            mouseMove(picker, row.intoX, row.intoY)
            verify(picker.hex !== "#1E4682")
            picker.enabled = false
            mouseRelease(picker, row.intoX, row.intoY)
            picker.enabled = true
            compare(picker.inputOwner, "")
            compare(applied.count, 0)
            compare(picker.hex, "#1E4682")
            picker.activate("apply")
            compare(applied.signalArguments[0][0], [30, 70, 130])
        }
        function test_multipleCanceledDragsReturnToLastReleasedDraft() {
            mousePress(picker, 210, 180)
            mouseRelease(picker, 250, 195)
            const draft = picker.hex
            verify(draft !== "#1E4682")
            let seed = 314159
            const random = maximum => {
                seed = (1664525 * seed + 1013904223) >>> 0
                return seed % maximum
            }
            for(let i=0;i<32;++i){
                const x = 181 + random(152), y = 160 + random(142)
                const toX = 25 + random(470), toY = 25 + random(470)
                mousePress(picker, x, y)
                mouseMove(picker, toX, toY)
                picker.enabled = false
                mouseRelease(picker, toX, toY)
                picker.enabled = true
                compare(picker.hex, draft, "canceled drag " + i)
                compare(picker.inputOwner, "")
                compare(applied.count, 0)
            }
        }
        function test_invalidHexBlocksApplyUntilValid() {
            picker.activate("hex")
            const editor = findChild(picker, "radialPickerHex")
            editor.text = "12345Z"
            picker.activate("apply")
            compare(applied.count, 0)
            verify(editor.visible)
            compare(picker.hex, "#1E4682")
            editor.text = "#123456"
            picker.activate("apply")
            compare(applied.count, 1)
            compare(applied.signalArguments[0][0], [18, 52, 86])
        }
        function test_releasedDraftIsPreserved() {
            mousePress(picker, 210, 180)
            mouseMove(picker, 320, 295)
            mouseRelease(picker, 320, 295)
            const draft = picker.channels
            verify(picker.hex !== "#1E4682")
            compare(applied.count, 0)
            picker.activate("apply")
            compare(applied.signalArguments[0][0], draft)
        }
    }
}
