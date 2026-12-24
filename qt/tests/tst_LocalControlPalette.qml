import QtQuick
import QtQuick.Layouts
import QtTest
import Phenix.Style as UI
import "../Phenix/Style/Paint.js" as Paint

Item {
    id: scene
    width: 660
    height: 282

    UI.CatppuccinTones { id: outerPalette; flavor: "mocha" }
    UI.CatppuccinTones { id: innerPalette; flavor: "latte" }
    UI.ControlTheme { id: manualTheme; tones: outerPalette }

    UI.Surface {
        id: outer
        anchors.fill: parent
        fillRole: "window"
        tones: outerPalette

        Text { x: 16; y: 12; color: outer.foreground; text: "Shell palette · Mocha"; font.bold: true }
        UI.PlainTextField { id: siblingField; x: 16; y: 43; width: 190; text: "Shell field" }
        UI.PlainButton { id: siblingButton; x: 16; y: 98; width: 190; text: "Shell button" }
        Item { id: outerWrapper; x: 16; y: 161; width: 190; height: 44 }

        UI.Surface {
            id: local
            x: 226; y: 12; width: 420; height: 254
            fillRole: "card"
            tones: innerPalette
            ColumnLayout {
                id: localLayout
                anchors.fill: parent
                anchors.margins: 16
                spacing: 8

                Text { text: "Card override · Latte"; color: local.foreground; font.bold: true }
                UI.PlainTextField { id: localField; Layout.fillWidth: true; text: "Inherits the card palette" }
                RowLayout {
                    Layout.fillWidth: true
                    UI.PlainButton {
                        id: localButton
                        Layout.fillWidth: true
                        text: "Local primary"
                        primary: true
                    }
                    UI.PlainButton {
                        id: manualButton
                        Layout.fillWidth: true
                        text: "Explicit override"
                        theme: manualTheme
                    }
                }
                UI.PasswordField {
                    id: localPassword
                    Layout.fillWidth: true
                    text: "example"
                    placeholderText: "Password field"
                }
                Item { Layout.fillHeight: true }
            }
        }

        UI.PlainTextField {
            id: moved
            parent: outerWrapper
            width: parent.width
            text: "Reparentable field"
        }
    }

    TestCase {
        name: "LocalControlPalette"
        when: windowShown
        function test_localPalette() {
            compare(localField.color, innerPalette.text);
            compare(localField.background.color, innerPalette.card);
            compare(localButton.background.color, innerPalette.accent);
            compare(localPassword.color, innerPalette.text);
            verify(Paint.contrast(localField.background.border.color, local.contentBackdrop) >= 3);
            verify(Paint.contrast(localField.color, localField.background.color) >= 4.5);
            // The neighboring section and explicit override stay in Mocha.
            compare(siblingField.color, outerPalette.text);
            compare(siblingButton.background.color, outerPalette.control);
            compare(manualButton.background.color, outerPalette.control);
        }

        function test_paletteSwapPreservesInputAndFocus() {
            localField.forceActiveFocus();
            localField.select(1, 4);
            innerPalette.flavor = "macchiato";
            compare(localField.color, innerPalette.text);
            compare(localButton.background.color, innerPalette.accent);
            compare(localField.selectedText, "nhe");
            verify(localField.activeFocus);
            innerPalette.flavor = "latte";
        }

        function test_reparentUsesNewPalette() {
            compare(moved.color, outerPalette.text);
            moved.parent = local;
            compare(moved.color, innerPalette.text);
            moved.parent = outerWrapper;
            compare(moved.color, outerPalette.text);
        }
    }
}
