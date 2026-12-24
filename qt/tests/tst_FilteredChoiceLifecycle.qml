import QtQuick
import QtTest
import "../Phenix/Style" as UI

Item {
    id: scene
    width: 520
    height: 360
    readonly property var original: [
        { id: "blue", name: "Blue desktop" },
        { id: "red", name: "Red desktop" },
        { id: "grey", name: "Grey desktop" }
    ]
    UI.FilterComboBox { id: choice; x: 8; y: 8; width: 194; height: 44 }
    SignalSpy { id: accepted; target: choice; signalName: "accepted" }

    TestCase {
        name: "FilteredChoiceLifecycle"
        when: windowShown
        function init() {
            choice.edited = false
            choice.explicitId = ""
            choice.choices = scene.original
            choice.startWithFirst()
            choice.selectText()
            accepted.clear()
        }
        function test_refresh_keeps_keyboard_intent_on_same_id() {
            keyClick(Qt.Key_Down)
            keyClick(Qt.Key_Down)
            compare(choice.suggestions[choice.highlighted].id, "red")
            choice.choices = [scene.original[2], scene.original[0], scene.original[1]]
            keyClick(Qt.Key_Return)
            compare(choice.value, "red")
            compare(accepted.count, 0)
        }
        function test_removed_choice_never_selects_neighbor() {
            // Search "desktop" (custom text), highlight Blue, remove Blue.
            for (let i=0; i<7; ++i) keyClick("desktop"[i])
            keyClick(Qt.Key_Down)
            compare(choice.suggestions[choice.highlighted].id, "blue")
            choice.choices = scene.original.slice(1)
            keyClick(Qt.Key_Return)
            compare(choice.value, "desktop")
            compare(accepted.count, 1)
        }
        function test_large_catalogue_remains_filterable_and_virtualized() {
            const count = 3000
            choice.choices = Array.from({length: count}, (_, i) => ({
                id: "entry-" + i, name: "Desktop " + i
            }))
            choice.selectText()
            keyClick(Qt.Key_Down)
            tryVerify(() => !!findChild(choice, "filterComboSuggestions"))
            const list = findChild(choice, "filterComboSuggestions")
            compare(list.count, count)
            verify(list.contentItem.children.length < 50)
            choice.selectText()
            for (let i=0; i<4; ++i) keyClick("2999"[i])
            tryCompare(list, "count", 1)
            keyClick(Qt.Key_Down)
            keyClick(Qt.Key_Return)
            compare(choice.value, "entry-2999")
        }
    }
}
