import QtQuick
import QtTest
import ".."

Item {
    id: scene
    width: 400
    height: 240

    StyledSlider { id: horizontal; x: 20; y: 20; width: 170; from: 0; to: 100; stepSize: 1 }
    StyledSlider {
        id: mirrored
        x: 20; y: 65; width: 170; from: 0; to: 100
        LayoutMirroring.enabled: true
    }
    StyledSlider {
        id: vertical
        x: 240; y: 20; height: 175; from: 0; to: 100
        orientation: Qt.Vertical
    }

    TestCase {
        name: "StyledSlider"
        when: windowShown

        function test_endpointsAndResize() {
            for (const width of [120, 170, 260]) {
                horizontal.width = width;
                horizontal.value = 0;
                compare(horizontal.leadingLength, 0);
                verify(horizontal.trailingLength > 0);
                horizontal.value = 50;
                verify(horizontal.bodyThickness >= 18);
                fuzzyCompare(horizontal.leadingLength, horizontal.trailingLength, 0.1);
                horizontal.value = 100;
                compare(horizontal.trailingLength, 0);
                verify(horizontal.leadingLength > 0);
            }
        }

        function test_direction() {
            mirrored.value = 0;
            vertical.value = 0;
            compare(mirrored.axisPosition, 1);
            compare(vertical.axisPosition, 1);
            verify(mirrored.reverse && vertical.reverse);
            mirrored.value = 100;
            vertical.value = 100;
            compare(mirrored.axisPosition, 0);
            compare(vertical.axisPosition, 0);
        }

        function test_subduedDoesNotChangeInput() {
            horizontal.value = 25;
            horizontal.subdued = true;
            verify(horizontal.enabled);
            verify(horizontal.activeTrackColor.a < horizontal.accentColor.a);
            mouseClick(horizontal, horizontal.width * 0.8, horizontal.height / 2);
            verify(horizontal.value > 70);
            horizontal.subdued = false;
            compare(horizontal.activeTrackColor, horizontal.accentColor);
        }

        function test_pointerKeyboardAndDisabled() {
            horizontal.value = 20;
            mouseClick(horizontal, horizontal.width * 0.74, horizontal.height / 2);
            verify(horizontal.value > 65 && horizontal.value < 82);
            const clicked = horizontal.value;
            horizontal.forceActiveFocus();
            keyClick(Qt.Key_Right);
            compare(horizontal.value, clicked + 1);
            horizontal.enabled = false;
            mouseClick(horizontal, horizontal.width * 0.2, horizontal.height / 2);
            compare(horizontal.value, clicked + 1);
            horizontal.enabled = true;
        }
    }
}
