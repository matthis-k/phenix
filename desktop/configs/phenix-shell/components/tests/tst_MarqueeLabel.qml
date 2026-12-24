import QtQuick
import QtTest
import ".." as Shell

Item {
    id: scene
    width: 280
    height: 100

    TestCase {
        name: "MarqueeLabel"
        when: windowShown

        Component {
            id: fixture
            Item {
                width: 220
                height: 40
                clip: true
                activeFocusOnTab: true
                property alias marquee: marquee
                property alias trailing: trailing
                Shell.MarqueeLabel {
                    id: marquee
                    width: 110
                    y: 8
                    autoplay: true
                    hoverTarget: parent
                    font.pixelSize: 14
                    font.family: "monospace"
                }
                Rectangle {
                    id: trailing
                    x: 130
                    width: 40
                    height: 20
                }
            }
        }

        function test_pauseScrollReset() {
            const panel = createTemporaryObject(fixture, scene);
            const title = panel.marquee;
            title.text = "Short";
            wait(30);
            verify(!title.scrolling);
            compare(title.labelItem.x, 0);
            const longTitle = "A deliberately long wireless headphone name";
            title.text = longTitle;
            tryCompare(title, "scrolling", true);
            compare(title.labelItem.elide, Text.ElideNone);
            const controlX = panel.trailing.x;
            wait(240);
            compare(title.offset, 0);
            tryVerify(() => title.offset > title.travel / 3, 5000);
            compare(panel.trailing.x, controlX);
            tryVerify(() => title.offset >= title.travel - 0.1, 8000);
            wait(500);
            verify(title.offset >= title.travel - 0.1);
            tryCompare(title, "offset", 0, 1600);
            tryVerify(() => title.offset > 0, 1500);
            title.text = longTitle.replace("wireless", "external");
            compare(title.offset, 0);
            verify(title.scrolling);
        }

        function test_clippedReducedMotionAndResize() {
            const panel = createTemporaryObject(fixture, scene);
            const title = panel.marquee;
            title.text = "Network in the garage by the back entrance";
            tryCompare(title, "scrolling", true);
            title.y = 90;
            tryCompare(title, "scrolling", false);
            compare(title.labelItem.elide, Text.ElideRight);
            title.y = 8;
            tryCompare(title, "scrolling", true);
            title.motionEnabled = false;
            compare(title.offset, 0);
            verify(!title.scrolling);
            title.width = 2000;
            title.motionEnabled = true;
            verify(!title.scrolling);
            panel.visible = false;
            title.width = 110;
            verify(!title.scrolling);
        }

        function test_hoverOnly() {
            const panel = createTemporaryObject(fixture, scene);
            const title = panel.marquee;
            title.autoplay = false;
            mouseMove(scene, 250, 70);
            title.text = "Long name that should not move until the row is hovered";
            verify(title.travel > 0);
            verify(!title.scrolling);
            compare(title.labelItem.elide, Text.ElideRight);
            mouseMove(panel, 155, 16);
            tryCompare(title, "scrolling", true);
            compare(title.offset, 0);
            tryVerify(() => title.offset > 0, 1700);
            mouseMove(scene, 250, 70);
            tryCompare(title, "scrolling", false);
            compare(title.offset, 0);
            compare(title.labelItem.elide, Text.ElideRight);
        }

        function test_keyboardFocusAndReducedMotion() {
            const panel = createTemporaryObject(fixture, scene);
            const title = panel.marquee;
            title.autoplay = false;
            title.text = "A long label reachable without a mouse";
            mouseMove(scene, 250, 70);
            scene.forceActiveFocus();
            compare(title.scrolling, false);
            panel.forceActiveFocus(Qt.TabFocusReason);
            tryCompare(title, "scrolling", true);
            title.motionEnabled = false;
            compare(title.scrolling, false);
            title.motionEnabled = true;
            scene.forceActiveFocus();
            compare(title.scrolling, false);
            compare(title.offset, 0);
        }

        function test_rtlAndStyledText() {
            const panel = createTemporaryObject(fixture, scene);
            const title = panel.marquee;
            title.text = "اسم سماعات لاسلكية طويل للغاية للاختبار";
            tryCompare(title, "scrolling", true);
            compare(title.labelItem.effectiveHorizontalAlignment, Text.AlignRight);
            compare(title.labelItem.x, -title.travel);
            title.textFormat = Text.StyledText;
            title.text = "<b>Wi-Fi</b>";
            tryCompare(title, "scrolling", false);
            title.text = "<b>Wi-Fi</b> label with a highlighted result beyond the viewport";
            tryCompare(title, "scrolling", true);
        }
    }
}
