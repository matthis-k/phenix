import QtQuick
import QtTest
import QtQuick.Layouts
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

    RowLayout {
        id: wideRow
        x: 25
        y: 145
        width: 350
        StyledSlider {
            id: cappedSlider
            Layout.fillWidth: true
            from: 0
            to: 100
            stepSize: 1
        }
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
            rtlToggle.checked = false;
        }

        function test_profilesAndLayout() {
            for (const [density, gap, radius, hit, body, trackWidth] of [
                ["standard", 16, 12, 28, 24, 44],
                ["compact", 12, 0, 24, 20, 40],
                ["roomy", 24, 8, 32, 28, 48],
                ["roomy", 24, 12, 36, 32, 52]
            ]) {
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
                compare(track.width, trackWidth);
                compare(track.x + track.width, toggle.indicator.width);
                compare(toggle.width, Math.min(56, hit * 2));
                compare(Config.spacing.unit, 4);
                compare(Config.spacing.sectionGap, gap);
                verify(toggle.height > track.height);
            }
        }

        function test_sliderClampsLayoutNotInput() {
            tryCompare(cappedSlider, "width", 224);
            mouseClick(cappedSlider, cappedSlider.width - 1, cappedSlider.height / 2);
            compare(cappedSlider.value, 100);
            wideRow.width = 124;
            tryCompare(cappedSlider, "width", 124);
            mouseClick(cappedSlider, 1, cappedSlider.height / 2);
            compare(cappedSlider.value, 0);
            wideRow.width = 350;
        }

        function test_switchLeavesTheWholeSlotClickable() {
            const track = findChild(toggle, "switchTrack");
            const thumb = findChild(toggle, "switchThumb");
            compare(thumb.width, 12);
            const leftCenter = thumb.x + thumb.width / 2;
            mouseClick(toggle, Math.floor(track.x / 2), 1);
            verify(toggle.checked);
            compare(thumb.width, 20);
            compare(thumb.x + thumb.width / 2 - leftCenter, track.width - track.height);
        }

        function test_switchUnderWidthPressureAndRtl() {
            const track = findChild(toggle, "switchTrack");
            const thumb = findChild(toggle, "switchThumb");
            const rtlTrack = findChild(rtlToggle, "switchTrack");
            compare(rtlTrack.x, 0);
            compare(rtlTrack.width, track.width);
            toggle.width = 18;
            tryCompare(track, "width", 18);
            compare(track.height, 18);
            verify(thumb.x >= track.x && thumb.x + thumb.width <= track.x + track.width);
            toggle.width = 76;
            tryCompare(track, "width", 44);
            compare(toggle.indicator.x + track.x + track.width, 76);
            toggle.width = Qt.binding(() => toggle.implicitWidth);
        }

        function test_switchThumbBalancesMarginsAtRest() {
            Config.cornerRadius = 0;
            for (const [hit, constrainedWidth, offInset, onInset] of [
                [24, 48, 5, 2], [28, 56, 6, 2], [32, 56, 7, 2], [36, 56, 8, 2],
                [28, 17, 4, 2]
            ]) {
                Config.controlHeight = hit;
                for (const control of [toggle, rtlToggle]) {
                    control.width = constrainedWidth;
                    const track = findChild(control, "switchTrack");
                    const thumb = findChild(control, "switchThumb");
                    for (const checked of [false, true]) {
                        control.checked = checked;
                        const expected = checked ? onInset : offInset;
                        const endInset = checked !== control.mirrored
                            ? track.x + track.width - thumb.x - thumb.width : thumb.x - track.x;
                        compare(thumb.y - track.y, expected);
                        compare(track.y + track.height - thumb.y - thumb.height, expected);
                        compare(endInset, expected);
                        compare(thumb.width, thumb.height);
                    }
                    control.width = Qt.binding(() => control.implicitWidth);
                }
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
            const rtlOff = rtlThumb.x + rtlThumb.width / 2;
            verify(rtlOff > off + thumb.width / 2);
            mouseClick(rtlToggle, rtlToggle.width - 1, 1);
            verify(rtlToggle.checked);
            verify(rtlThumb.x + rtlThumb.width / 2 < rtlOff);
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
