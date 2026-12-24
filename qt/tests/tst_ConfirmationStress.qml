import QtQuick
import QtTest
import QtQuick.Controls.Basic as C
import "../Phenix/Style" as UI

Item {
    id: scene
    width: 430; height: 130
    property int calls: 0
    property string chosen: ""
    UI.SessionConfirmation { id: confirm; scope: scene }
    C.Button {
        id: first
        width: 120; height: 40
        Keys.forwardTo: [firstBinding]
        UI.Intent { id: firstIntent; key: "first"; label: "First"; requiresConfirmation: true }
        UI.IntentBinding {
            id: firstBinding; button: first; coordinator: confirm; intent: firstIntent
            onRequested: key => { scene.calls++; scene.chosen = key }
        }
    }
    C.Button {
        id: second
        x: 130; width: 120; height: 40
        Keys.forwardTo: [secondBinding]
        UI.Intent { id: secondIntent; key: "second"; label: "Second"; requiresConfirmation: true }
        UI.IntentBinding {
            id: secondBinding; button: second; coordinator: confirm; intent: secondIntent
            onRequested: key => { scene.calls++; scene.chosen = key }
        }
    }
    TestCase {
        name: "SharedConfirmationStress"
        when: windowShown
        function init() {
            confirm.cancelConfirmation()
            first.enabled = true
            first.visible = true
            scene.calls = 0
            scene.chosen = ""
        }
        function test_press_before_guard_cannot_confirm_after_guard() {
            mouseClick(first)
            compare(confirm.pendingButton, first)
            mousePress(first)
            wait(confirm.guardInterval + 40)
            mouseRelease(first)
            compare(scene.calls, 0)
            mouseClick(first)
            compare(scene.calls, 1)
            compare(scene.chosen, "first")
        }
        function test_switch_target_requires_separate_confirm() {
            mouseClick(first)
            wait(confirm.guardInterval + 40)
            mouseClick(second)
            compare(confirm.pendingButton, second)
            compare(scene.calls, 0)
            wait(confirm.guardInterval + 40)
            mouseClick(second)
            compare(scene.calls, 1)
            compare(scene.chosen, "second")
        }
        function test_cancels_when_hidden_disabled_or_outside() {
            mouseClick(first)
            first.visible = false
            compare(confirm.pendingButton, null)
            first.visible = true
            mouseClick(first)
            first.enabled = false
            compare(confirm.pendingButton, null)
            first.enabled = true
            mouseClick(first)
            mouseClick(scene, 405, 90)
            compare(confirm.pendingButton, null)
            compare(scene.calls, 0)
        }
    }
}
