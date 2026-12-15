import QtQuick
import QtTest
import QtQuick.Controls.Basic as Controls
import "../../style/Phenix/Style" as UI

Item {
    id: scene
    width: 360
    height: 140
    property int routedCalls: 0
    property int localCalls: 0
    property string routedKey: ""

    UI.SessionConfirmation { id: confirmation; scope: scene }
    UI.PlainButton {
        id: destructive
        width: 160
        text: action.label
        autoRepeat: false
        Keys.forwardTo: [bindingModel]

        UI.Intent { id: action; key: "remove"; label: "Remove"; requiresConfirmation: true; icon: "user-trash-symbolic" }
        UI.IntentBinding {
            id: bindingModel
            button: destructive
            intent: action
            coordinator: confirmation
            onRequested: key => { scene.routedCalls++; scene.routedKey = key; }
        }
        Accessible.name: bindingModel.accessibleName
    }

    UI.PlainButton {
        id: ordinary
        x: 175
        width: 160
        text: immediate.label

        UI.Intent { id: immediate; key: "preview"; label: "Preview"; run: () => scene.localCalls++ }
        UI.IntentBinding {
            button: ordinary
            intent: immediate
            onRequested: key => { scene.routedCalls++; scene.routedKey = key; }
        }
    }

    property bool observed: false
    property int toggleCalls: 0

    Controls.Switch {
        id: ordinarySwitch
        y: 58
        UI.ToggleIntent {
            button: ordinarySwitch
            observed: scene.observed
            onChangeRequested: requested => { if (requested) scene.toggleCalls++; }
        }
    }

    TestCase {
        name: "IntentBinding"
        when: windowShown

        function init() {
            confirmation.cancelConfirmation();
            scene.routedCalls = 0;
            scene.localCalls = 0;
            scene.routedKey = "";
            scene.observed = false;
            scene.toggleCalls = 0;
            bindingModel.blocked = false;
            bindingModel.working = false;
        }

        function test_in_place_and_safe_click_guard() {
            mouseClick(destructive);
            compare(bindingModel.state, "armed");
            compare(bindingModel.displayIcon, "emblem-ok-symbolic");
            compare(bindingModel.accessibleName, "Confirm Remove");
            mouseClick(destructive);
            compare(scene.routedCalls, 0);
            wait(confirmation.guardInterval + 40);
            mouseClick(destructive);
            compare(scene.routedCalls, 1);
            compare(scene.routedKey, "remove");
            compare(bindingModel.state, "");
            compare(bindingModel.displayIcon, "user-trash-symbolic");
        }

        function test_keyboard_uses_same_guard() {
            destructive.forceActiveFocus();
            keyClick(Qt.Key_Return);
            compare(bindingModel.state, "armed");
            keyClick(Qt.Key_Return);
            compare(scene.routedCalls, 0);
            wait(confirmation.guardInterval + 40);
            keyClick(Qt.Key_Return);
            compare(scene.routedCalls, 1);
            verify(destructive.activeFocus);
        }

        function test_working_state_cannot_dispatch() {
            bindingModel.working = true;
            bindingModel.blocked = true;
            compare(bindingModel.tooltip, "Working…");
            compare(bindingModel.displayIcon, "view-refresh-symbolic");
            mouseClick(destructive);
            compare(scene.routedCalls, 0);
            bindingModel.working = false;
            compare(bindingModel.tooltip, "Remove");
        }

        function test_standard_switch_waits_for_observation() {
            compare(ordinarySwitch.checked, false);
            mouseClick(ordinarySwitch);
            compare(scene.toggleCalls, 1);
            compare(ordinarySwitch.checked, false);
            scene.observed = true;
            compare(ordinarySwitch.checked, true);
            compare(scene.toggleCalls, 1);
        }

        function test_plain_button_callback_has_one_path() {
            mouseClick(ordinary);
            compare(scene.localCalls, 1);
            compare(scene.routedCalls, 0);
            compare(confirmation.pendingButton, null);
        }
    }
}
