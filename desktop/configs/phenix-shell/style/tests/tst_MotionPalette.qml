import QtQuick
import QtQuick.Controls.Basic
import QtTest
import "../Phenix/Style" as Style

Item {
    width: 360
    height: 300

    Style.MotionPalette { id: palette }

    Button { id: toggle; text: "Details"; onClicked: frame.expanded = !frame.expanded }

    Style.DisclosureFrame {
        id: frame
        y: 40
        width: 200
        height: implicitHeight
        palette: palette
        restoreFocusTo: toggle

        Rectangle {
            width: parent.width
            implicitHeight: 120
            height: implicitHeight
            TextField { id: field; y: 8; text: "Detail" }
        }
    }

    Style.DisclosureFrame {
        id: sizedViewport
        y: 170
        width: 200
        expanded: true
        height: 110
        naturalContentHeight: sizedBody.implicitHeight
        Item {
            id: sizedBody
            width: parent.width
            height: sizedViewport.height
        }
    }

    Rectangle {
        id: motionProbe
        x: 240
        width: 12
        height: 12

        Style.MotionNumberBehavior on opacity {
            palette: palette
            role: Style.MotionPalette.Feedback
            durationOverride: 700
            bezierOverride: [0.2, 0, 0.1, 1, 1, 1]
        }
    }

    TestCase {
        name: "SharedMotionPalette"
        when: windowShown

        function cleanup() {
            palette.reducedMotion = true;
            frame.expanded = false;
            motionProbe.opacity = 1;
            palette.durationScale = 1;
            palette.reducedMotion = false;
        }

        function test_rolesAndScale() {
            compare(palette.duration(Style.MotionPalette.Feedback), 100);
            compare(palette.duration(Style.MotionPalette.Disclosure), 220);
            compare(palette.duration(Style.MotionPalette.Panel), 320);
            verify(palette.easingType(Style.MotionPalette.Enter) !== palette.easingType(Style.MotionPalette.Exit));
            palette.durationScale = 0.5;
            compare(palette.duration(Style.MotionPalette.Disclosure), 110);
            palette.durationScale = 0;
            compare(palette.duration(Style.MotionPalette.Disclosure), 0);
        }

        function test_reducedMotionOverridesExplicitDuration() {
            palette.reducedMotion = true;
            frame.expanded = true;
            compare(frame.height, 120);
            motionProbe.opacity = 0.4;
            compare(motionProbe.opacity, 0.4);
            frame.expanded = false;
            compare(frame.height, 0);
            verify(!frame.presenting);
        }

        function test_reducedMotionTakesEffectMidTransition() {
            frame.expanded = true;
            tryVerify(() => frame.progress > 0 && frame.progress < 1);
            palette.reducedMotion = true;
            compare(frame.progress, 1);
            frame.expanded = false;
            compare(frame.progress, 0);
        }

        function test_clipRetainsBodyAndDisablesControls() {
            frame.expanded = true;
            tryCompare(frame, "progress", 1);
            field.forceActiveFocus();
            verify(field.activeFocus);
            frame.expanded = false;
            verify(frame.presenting);
            verify(!frame.contentItem.enabled);
            tryVerify(() => toggle.activeFocus);
            tryCompare(frame, "progress", 0);
            verify(!frame.visible);
        }

        function test_reducedMotionReturnsFocus() {
            palette.reducedMotion = true;
            frame.expanded = true;
            field.forceActiveFocus();
            verify(field.activeFocus);
            frame.expanded = false;
            verify(toggle.activeFocus);
            compare(frame.height, 0);
        }

        function test_viewportAllocatedBodyKeepsNaturalHeight() {
            compare(sizedBody.height, 110)
            compare(sizedViewport.contentHeight, 0)
            compare(sizedViewport.implicitHeight, 0)
            sizedBody.implicitHeight = 32
            compare(sizedViewport.contentHeight, 32)
            compare(sizedViewport.implicitHeight, 32)
            compare(sizedBody.height, 110)
            sizedBody.implicitHeight = 0
            compare(sizedViewport.implicitHeight, 0)
        }

        function test_reverseFromCurrentGeometry() {
            mouseClick(toggle);
            tryCompare(frame, "progress", 1);
            mouseClick(toggle);
            tryVerify(() => frame.progress < 0.85 && frame.progress > 0);
            const before = frame.progress;
            frame.expanded = true;
            compare(frame.progress, before);
            tryCompare(frame, "progress", 1);
        }
    }
}
