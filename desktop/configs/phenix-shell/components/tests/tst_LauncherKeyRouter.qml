import QtQuick
import QtTest
import "../../style/Phenix/Style" as UI
import "../../launcher/logic" as State

Item {
    id: scene
    width: 360
    height: 100
    property int closed: 0
    property var operations: []

    QtObject {
        id: state
        property string query: ""
        readonly property string activeNodeKey: ""
        readonly property string currentTreeKey: ""
        readonly property int selectedIndex: 0
        readonly property QtObject navigation: QtObject {
            function moveSelection(delta) { scene.operations = scene.operations.concat(["move:" + delta]); }
            function isInTree() { return false; }
            function toggleCollapseResultTree() { scene.operations = scene.operations.concat(["collapse"]); }
            function toggleExpandResultTree() { scene.operations = scene.operations.concat(["expand"]); }
        }
        readonly property QtObject actions: QtObject {
            function runRecipeSlot(slot) { scene.operations = scene.operations.concat([slot]); }
        }
    }

    State.LauncherKeyRouter {
        id: keys
        controller: state
        onClearRequested: state.query = ""
        onCloseRequested: scene.closed++
        onActivateRequested: alternate => scene.operations = scene.operations.concat(["activate:" + alternate])
        onInteractionRequested: (key, qtKey) => scene.operations = scene.operations.concat(["alt:" + key])
    }

    UI.SearchField {
        id: field
        width: 300
        text: state.query
        placeholderText: "Search apps"
        onTextEdited: state.query = text
        Keys.onPressed: event => { if (keys.handle(event, length)) event.accepted = true; }
    }

    TestCase {
        name: "LauncherKeyRouter"
        when: windowShown

        function init() {
            state.query = "";
            scene.operations = [];
            scene.closed = 0;
            field.forceActiveFocus();
        }

        function test_editing_and_two_stage_escape() {
            keyClick(Qt.Key_F);
            keyClick(Qt.Key_I);
            compare(state.query, "fi");
            keyClick(Qt.Key_Backspace);
            compare(state.query, "f");
            keyClick(Qt.Key_Escape);
            compare(state.query, "");
            compare(scene.closed, 0);
            keyClick(Qt.Key_Escape);
            compare(scene.closed, 1);
        }

        function test_navigation_completion_and_activation_intents() {
            keyClick(Qt.Key_J, Qt.ControlModifier);
            keyClick(Qt.Key_H, Qt.ControlModifier);
            keyClick(Qt.Key_L, Qt.ControlModifier);
            keyClick(Qt.Key_Tab);
            keyClick(Qt.Key_Return, Qt.ShiftModifier);
            keyClick(Qt.Key_H, Qt.AltModifier);
            compare(scene.operations.join(","), "move:1,collapse,expand,complete,activate:true,alt:h");
            compare(state.query, "");
        }
    }
}
