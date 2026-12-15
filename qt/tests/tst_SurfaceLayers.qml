import QtQuick
import QtTest
import Phenix.Style as Style
import "../Phenix/Style/Paint.js" as Paint

Item {
    id: scene
    width: 820
    height: 330

    Style.CatppuccinTones { id: palette; flavor: "mocha" }

    Style.Surface {
        id: windowSurface
        width: 600
        height: 310
        fillRole: "layer"
        tones: palette

        Text {
            x: 16; y: 12; color: windowSurface.foreground
            text: "Window surface"
        }

        Item {
            anchors.fill: parent
            Item {
                anchors.fill: parent
                Style.Surface {
                    id: card
                    x: 16; y: 40; width: 408; height: 254
                    Text { x: 14; y: 10; color: card.foreground; text: "Card through two layout wrappers" }
                    Style.Surface {
                        id: transparentWrapper
                        anchors.fill: parent
                        color: "transparent"

                        Style.Surface {
                            id: inset
                            x: 14; y: 40; width: 380; height: 192
                            Text { x: 14; y: 10; color: inset.foreground; text: "Group through a transparent surface" }
                            Style.Surface {
                                id: deeper
                                x: 14; y: 42; width: 352; height: 130
                                Text { x: 14; y: 10; color: deeper.foreground; text: "Deep surface" }
                                Style.Surface {
                                    id: capped
                                    x: 14; y: 42; width: 324; height: 62
                                    border.color: palette.actionOutline(color, palette.text)
                                    border.width: 1
                                    Text { anchors.centerIn: parent; color: capped.foreground; text: "Same tone at palette limit" }
                                }
                            }
                        }
                    }
                }
            }
        }

        Style.Surface {
            id: sibling
            x: 444; y: 40; width: 140; height: 254
            Text { x: 12; y: 10; color: sibling.foreground; text: "Sibling card" }
        }
    }

    Style.Surface {
        id: manual
        x: 620; y: 40; width: 184; height: 170
        fillRole: "card"
        surfaceColor: "#514068"
        tones: palette
        Text { x: 12; y: 10; color: manual.foreground; text: "Explicit override" }
        Item { id: relocation; anchors.fill: parent }

        Style.Surface {
            id: moved
            parent: relocation
            x: 12; y: 42; width: 160; height: 48
            fillRole: "layer"
            Text { anchors.centerIn: parent; color: moved.foreground; text: "Local layer" }
        }
    }

    TestCase {
        name: "SurfaceLayers"
        when: windowShown

        function test_stepAndSiblings() {
            compare(windowSurface.color, palette.window);
            compare(card.color, palette.card);
            compare(sibling.color, card.color);
            compare(inset.color, palette.control);
            compare(deeper.color, palette.groove);
            compare(capped.color, deeper.color);
            compare(transparentWrapper.surfaceDepth, card.surfaceDepth);
            compare(inset.colorParentSurface, transparentWrapper);
            compare(transparentWrapper.contentBackdrop, card.contentBackdrop);
            compare(Paint.enclosingSurface(inset), transparentWrapper);
        }

        function test_customSequenceAndEmptyFallback() {
            palette.surfaceSteps = [Qt.color("#121820"), Qt.color("#2c384f")];
            compare(windowSurface.color, Qt.color("#121820"));
            compare(card.color, Qt.color("#2c384f"));
            compare(inset.color, card.color);
            compare(manual.color, Qt.color("#514068"));
            palette.surfaceSteps = [];
            compare(card.color, palette.card);
            compare(inset.color, palette.control);
            palette.surfaceSteps = Qt.binding(() => [palette.window, palette.card, palette.control, palette.groove]);
        }

        function test_livePaletteAndOverride() {
            palette.flavor = "latte";
            compare(card.color, palette.card);
            compare(inset.color, palette.control);
            compare(manual.color, Qt.color("#514068"));
            verify(Paint.contrast(card.foreground, card.contentBackdrop) >= 4.5);
            verify(Paint.contrast(manual.foreground, manual.contentBackdrop) >= 4.5);
            palette.flavor = "mocha";
        }

        function test_reparentInheritsNewBackdrop() {
            moved.parent = inset;
            compare(moved.colorParentSurface, inset);
            compare(moved.color, palette.groove);
            moved.parent = relocation;
            compare(moved.color, palette.control);
        }

    }
}
