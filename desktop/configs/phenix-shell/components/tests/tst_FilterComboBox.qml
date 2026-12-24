import QtQuick
import QtTest
import ".." as UI

Item {
    width: 400
    height: 320
    readonly property var theme: ({ unit: 4, radius: 12, controlHeight: 28, text: "#cdd6f4",
        subtext1: "#bac2de", base: "#1e1e2e", surface0:"#313244", surface1: "#45475a", blue: "#89b4fa", crust: "#11111b" })
    UI.FilterComboBox {
        id: combo
        x: 8; y: 8; width: 300; height: 44
        theme: parent.theme
        choices: [ {id:"normal",name:"Default desktop"}, {id:"review",name:"Review desktop"}, {id:"sway",name:"Workspace"} ]
    }
    SignalSpy { id: accepted; target: combo; signalName: "accepted" }
    TestCase {
        name: "GreeterAutocomplete"
        when: windowShown
        function replaceText(text) {
            combo.selectText();
            for (let i = 0; i < text.length; i++) keyClick(text[i]);
        }
        function test_filter_requires_intent_to_select() {
            compare(combo.value, "normal");
            replaceText("rev");
            compare(combo.suggestions.length, 1);
            compare(combo.suggestions[0].id, "review");
            compare(combo.value, "rev");
            verify(combo.custom);
            keyClick(Qt.Key_Return);
            compare(accepted.count, 1);
            compare(combo.value, "rev");
            replaceText("rev");
            keyClick(Qt.Key_Down);
            keyClick(Qt.Key_Return);
            compare(accepted.count, 1);
            compare(combo.value, "review");
            verify(!combo.custom);
        }
        function test_unmatched_and_exact() {
            replaceText("visitor");
            compare(combo.suggestions.length, 0);
            compare(combo.value, "visitor");
            verify(combo.custom);
            replaceText("sway");
            compare(combo.value, "sway");
            verify(!combo.custom);
        }
    }
}
