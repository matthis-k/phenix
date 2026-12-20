import QtQuick
import QtTest
import Phenix.Style as UI
import "../Phenix/Style/Paint.js" as Paint

UI.Surface {
    id: scene
    width: 650; height: 245
    fillRole: "window"
    tones: mocha
    property int underlyingClicks: 0
    UI.CatppuccinTones { id: mocha; flavor: "mocha" }
    UI.CatppuccinTones { id: latte; flavor: "latte" }

    UI.Surface {
        id: card
        x: 16; y: 16; width: 320; height: 210
        tones: latte
        Item { id: anchor; x: 12; y: 12; width: 110; height: 30 }
        Text { x: 12; y: 12; text: "Latte card in Mocha"; color: latte.text; font.bold: true }
        UI.ActionList {
            id: menu
            x: 10; y: 46; width: 300; height: 150
            sections: [{ title: "Network actions", rows: [
                { id: "connect", label: "Connect", shortcut: "↵" },
                { separator: true },
                { id: "trust", label: "Trust this network" }
            ] }]
        }
    }

    Item {
        id: detachedOverlay
        anchors.fill: parent
        MouseArea {
            x: 353; y: 35; width: 270; height: 70
            onClicked: scene.underlyingClicks++
        }
        UI.TooltipBubble {
            id: detachedTip
            x: 358; y: 40
            width: implicitWidth; height: implicitHeight
            title: "Connected to Guest"
            detail: "Tooltip in the window overlay"
            // Set dynamically so this test can also prove the old behavior.
            Component.onCompleted: if ("paletteAnchor" in detachedTip) detachedTip.paletteAnchor = anchor
        }
        UI.TooltipBubble {
            id: defaultTip
            x: 358; y: 122
            width: implicitWidth; height: implicitHeight
            title: "No local theme"
            detail: "Falls back to Phenix"
        }
    }

    UI.TooltipBubble {
        id: sizingTip
        x: 358; y: 180
        width: implicitWidth; height: implicitHeight
    }

    SignalSpy { id: menuSpy; target: menu; signalName: "actionRequested" }
    TestCase {
        name: "PopupPalette"
        when: windowShown
        function test_detachedTipUsesAnchor() {
            compare(detachedTip.color, latte.card);
            compare(detachedTip.titleInk, latte.text);
            verify(Paint.contrast(Paint.over(detachedTip.mutedText, detachedTip.color), detachedTip.color) >= 4.5);
            verify(!detachedTip.enabled);
            compare(defaultTip.tones, mocha);
            const clicks = scene.underlyingClicks;
            mouseClick(scene, detachedTip.x + 8, detachedTip.y + 8);
            compare(scene.underlyingClicks, clicks + 1);
            detachedTip.accent = "#1d4ed8";
            compare(detachedTip.titleInk, "#1d4ed8");
            detachedTip.accent = "#ffffff";
            compare(detachedTip.titleInk, latte.text);
            detachedTip.accent = Qt.binding(() => detachedTip.tones.text);
        }

        function test_menuInheritsAndKeepsKeyboardTarget() {
            verify(menu.focusAction("trust"));
            const row = menu.actionRows()[1];
            compare(row.tones, latte);
            compare(row.background.tones, latte);
            card.tones = mocha;
            compare(row.tones, mocha);
            verify(row.activeFocus);
            menuSpy.clear();
            keyClick(Qt.Key_Return);
            compare(menuSpy.count, 1);
            compare(menuSpy.signalArguments[0][0], "trust");
            card.tones = latte;
        }

        function test_shortTooltipUsesOneLineAtNaturalWidth() {
            const detail = findChild(sizingTip, "tooltipDetail");
            for (const label of ["Shut down", "Restart", "Hibernate", "Log out", "Lock Session", "Wi-Fi"]) {
                sizingTip.detail = label;
                tryCompare(detail, "lineCount", 1);
                verify(!detail.truncated, label);
                verify(sizingTip.width <= sizingTip.maximumWidth);
            }
        }

        function test_tooltipStillBoundsLongAndMultilineText() {
            const detail = findChild(sizingTip, "tooltipDetail");
            sizingTip.detail = "Volume: 65%\nSpeakers";
            tryCompare(detail, "lineCount", 2);
            verify(!detail.truncated);
            sizingTip.maximumWidth = 100;
            sizingTip.detail = "A longer description that cannot fit on a single line at this width";
            tryCompare(detail, "lineCount", 2);
            verify(detail.truncated);
            compare(sizingTip.width, 100);
            sizingTip.maximumWidth = 288;
            sizingTip.detail = "";
        }

        function test_zExplicitAndReparentedTooltip() {
            detachedTip.tones = mocha;
            compare(detachedTip.color, mocha.card);
            detachedTip.tones = Qt.binding(() => Paint.scopeSurface(detachedTip.paletteAnchor ?? detachedTip)?.tones ?? UI.PhenixConfig.tones);
            anchor.parent = scene;
            compare(detachedTip.color, mocha.card);
            anchor.parent = card;
            compare(detachedTip.color, latte.card);
            detachedTip.paletteAnchor = card;
            compare(detachedTip.color, latte.card);
            detachedTip.paletteAnchor = anchor;
        }
    }
}
