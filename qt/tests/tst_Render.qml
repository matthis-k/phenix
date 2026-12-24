import QtQuick
import QtQuick.Layouts
import QtTest
import Phenix.Style as Style
import "../examples"

Item {
    Gallery { id: gallery }

    Window {
        id: study
        visible: true
        width: 752
        height: 480
        color: Style.PhenixConfig.tones.backdrop
        Item {
            id: comparisons
            anchors.fill: parent
            Rectangle { anchors.fill: parent; color: study.color }
            RowLayout {
                anchors.fill: parent
                anchors.margins: 20
                spacing: 20
                ColumnLayout {
                    Layout.fillWidth: true
                    Text { text: "Manual spacing"; color: Style.PhenixConfig.tones.text; font.pixelSize: 21 }
                    ManualSpacing { id: manual; Layout.fillWidth: true }
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    Text { text: "Automatic spacing"; color: Style.PhenixConfig.tones.text; font.pixelSize: 21 }
                    AutomaticSpacing { id: auto; Layout.fillWidth: true }
                }
            }
        }
    }

    TestCase {
        name: "GalleryCapture"
        function capture(item, path) {
            let saved = false;
            wait(70);
            verify(item.grabToImage(result => { saved = result.saveToFile(path); }));
            tryVerify(() => saved);
        }

        function test_captures() {
            Style.PhenixConfig.flavor = "mocha";
            capture(gallery.art, "01-Phenix-Mocha.png");
            capture(comparisons, "04-Phenix-spacing.png");
            compare(manual.implicitHeight, auto.implicitHeight);
            Style.PhenixConfig.baseRadius = 0;
            capture(gallery.art, "02-Phenix-Square.png");
            Style.PhenixConfig.baseRadius = 12;
            Style.PhenixConfig.flavor = "latte";
            capture(gallery.art, "03-Phenix-Latte.png");
        }
    }
}
