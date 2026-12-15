import QtQuick
import QtTest
import Phenix.Style as Style
import "../examples"

Item {
    width: 1100
    height: 680
    ComplexGallery { id: gallery }
    Item {
        id: scrollStudy
        width: 480
        height: 400
        visible: false
        Rectangle { anchors.fill: parent; color: Style.PhenixConfig.tones.backdrop }
        ScrollLayers { id: feed; anchors.centerIn: parent; contentY: 165 }
    }
    TestCase {
        name: "ComplexStyleCaptures"
        when: windowShown
        function capture(file, item = gallery.art) {
            let saved = false;
            wait(70);
            verify(item.grabToImage(result => { saved = result.saveToFile(file); }));
            tryVerify(() => saved);
        }

        function test_matrix() {
            Style.PhenixConfig.baseRadius = 20;
            Style.PhenixConfig.flavor = "mocha";
            capture("01-complex-wide-terminal.png");
            gallery.width = 870;
            gallery.terminal = false;
            gallery.tabBar.currentIndex = 1;
            capture("02-complex-compact-underline.png");
            gallery.width = 1100;
            Style.PhenixConfig.baseRadius = 12;
            Style.PhenixConfig.flavor = "latte";
            capture("03-complex-wide-latte.png");
            Style.PhenixConfig.baseRadius = 0;
            Style.PhenixConfig.flavor = "mocha";
            gallery.terminal = true;
            capture("04-complex-square.png");
            Style.PhenixConfig.baseRadius = 20;
            scrollStudy.visible = true;
            capture("05-scrolled-cards.png", scrollStudy);
        }
    }
}
