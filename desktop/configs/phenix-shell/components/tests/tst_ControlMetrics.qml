import QtQuick
import QtTest
import qs.services
import ".."

Item {
    width: 400
    height: 200

    StyledSlider { id: slider; x: 25; y: 30; width: 150 }
    DashboardToggleSwitch { id: toggle; x: 240; y: 30 }
    DashboardToggleSwitch {
        id: rtlToggle
        x: 240
        y: 85
        LayoutMirroring.enabled: true
    }

    TestCase {
        name: "SharedControlMetrics"
        when: windowShown

        function cleanup() {
            Config.density = "standard";
            Config.cornerRadius = 12;
            Config.controlHeight = 28;
            toggle.checked = false;
            toggle.enabled = true;
        }

        function test_profilesAndLayout() {
            for (const [density, gap, radius, hit, body] of [["standard", 16, 12, 28, 20], ["compact", 12, 0, 24, 16], ["roomy", 24, 8, 32, 24]]) {
                Config.density = density;
                Config.cornerRadius = radius;
                Config.controlHeight = hit;
                tryCompare(slider, "height", hit);
                tryCompare(toggle, "height", hit);
                compare(slider.bodyThickness, body);
                compare(toggle.trackHeight, body);
                compare(slider.outerRadius, radius);
                const track = findChild(toggle, "switchTrack");
                compare(track.radius, Math.min(body / 2, radius));
                compare(toggle.width, Math.min(56, hit * 2));
                compare(Config.spacing.unit, 4);
                compare(Config.spacing.sectionGap, gap);
                verify(toggle.height > track.height);
            }
        }

        function test_switchDragFollowsNativePosition() {
            const thumb = findChild(toggle, "switchThumb");
            const off = thumb.x;
            mousePress(toggle, 8, toggle.height / 2);
            mouseMove(toggle, toggle.width * 0.6, toggle.height / 2);
            mouseMove(toggle, toggle.width * 0.8, toggle.height / 2);
            verify(thumb.x > off && !toggle.checked);
            mouseRelease(toggle, toggle.width * 0.8, toggle.height / 2);
            verify(toggle.checked);
        }

        function test_switchPointerKeyboardRtlAndDisabled() {
            const thumb = findChild(toggle, "switchThumb");
            const rtlThumb = findChild(rtlToggle, "switchThumb");
            const off = thumb.x;
            verify(rtlThumb.x > off);
            mouseClick(toggle, toggle.width / 2, 1);
            verify(toggle.checked);
            verify(thumb.x > off);
            toggle.forceActiveFocus();
            keyClick(Qt.Key_Space);
            verify(!toggle.checked);
            compare(thumb.x, off);
            toggle.enabled = false;
            mouseClick(toggle);
            verify(!toggle.checked);
        }
    }
}
