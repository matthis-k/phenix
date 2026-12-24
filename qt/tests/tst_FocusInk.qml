import QtQuick
import QtTest
import Phenix.Style as UI
import "../Phenix/Style/Paint.js" as Paint

UI.Surface {
    id: scene
    width: 580; height: 245; radius: 0
    fillRole: "window"
    UI.Tones {
        id: pale
        card: "#eff1f5"
        control: "#e6e9ef"
        accent: "#dee2eb"
        text: "#4c4f69"
    }
    UI.CatppuccinTones { id: standard; flavor: "latte" }
    UI.Surface {
        id: card
        x: 16; y: 16; width: 548; height: 213
        tones: pale
        Text { x: 16; y: 12; text: "Keyboard focus · pale custom accent"; color: card.foreground; font.bold: true }
        UI.PlainTextField { id: field; x: 16; y: 44; width: 234; placeholderText: "Network password" }
        UI.PlainButton { id: button; x: 16; y: 107; width: 234; text: "Connect" }
        UI.ActionRow { id: row; x: 276; y: 44; width: 252; text: "Trust this network" }
        UI.ValueSlider { id: slider; x: 276; y: 107; width: 234; value: 0.62 }
    }

    TestCase {
        name: "FocusInk"
        when: windowShown
        function focusByKey(item) {
            item.forceActiveFocus(Qt.TabFocusReason);
            verify(item.activeFocus);
            if (item !== field) verify(item.visualFocus);
        }
        function test_field() {
            focusByKey(field);
            verify(Paint.contrast(field.background.border.color, field.background.color) >= 3);
            verify(field.background.border.width >= 2);
        }
        function test_button() {
            focusByKey(button);
            verify(Paint.contrast(button.background.border.color, button.background.color) >= 3);
            card.tones = standard;
            compare(button.background.border.color, standard.accent);
            verify(button.activeFocus);
            card.tones = pale;
        }
        function test_action_row() {
            focusByKey(row);
            verify(Paint.contrast(row.background.border.color, row.background.paintedBackground) >= 3);
        }
        function test_slider() {
            focusByKey(slider);
            verify(Paint.contrast(findChild(slider, "sliderFocusRing").border.color, card.contentBackdrop) >= 3);
            const old = slider.value;
            keyClick(Qt.Key_Right);
            verify(slider.value > old);
        }
        function test_tab_path() {
            focusByKey(field);
            keyClick(Qt.Key_Tab);
            verify(button.activeFocus);
            keyClick(Qt.Key_Tab);
            verify(slider.activeFocus);
            keyClick(Qt.Key_Backtab, Qt.ShiftModifier);
            verify(button.activeFocus);
        }
    }
}
