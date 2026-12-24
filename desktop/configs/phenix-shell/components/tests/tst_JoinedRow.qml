import QtQuick
import QtQuick.Layouts
import QtTest
import ".." as Shell

Rectangle {
    id: scene
    width: 360
    height: 150
    color: "#171721"

    QtObject {
        id: tokens
        property int radius: 12
        readonly property int unit: 4
        readonly property int controlHeight: 28
        readonly property color blue: "#89b4fa"
        readonly property color text: "#cdd6f4"
        readonly property color crust: "#11111b"
        readonly property color subtext1: "#bac2de"
        readonly property color surface0: "#313244"
        readonly property color surface1: "#45475a"
    }

    component TestButton: Shell.PlainButton {
        theme: tokens
        Layout.preferredWidth: 96
        onClicked: checks.clicks++
    }

    Shell.JoinedRow {
        id: row
        x: 16
        y: 32

        TestButton { id: first; text: "Power saver" }
        Item { id: separator; visible: false; implicitWidth: 4 }
        Repeater {
            id: profiles
            model: ["Balanced", "Performance"]
            TestButton {
                required property string modelData
                required property int index
                visible: index !== 0 || checks.middleVisible
                text: modelData
                primary: index === 0
            }
        }
    }

    TestCase {
        id: checks
        name: "JoinedRow"
        when: windowShown
        property bool middleVisible: true
        property int clicks: 0

        function init() {
            tokens.radius = 12;
            row.spacing = 0;
            row.layoutDirection = Qt.LeftToRight;
            middleVisible = true;
            separator.visible = false;
            clicks = 0;
        }

        function test_insideCornersAreSquare() {
            const middle = profiles.itemAt(0);
            const last = profiles.itemAt(1);
            compare(first.background.topLeftRadius, 8);
            compare(first.background.topRightRadius, 0);
            compare(middle.background.topLeftRadius, 0);
            compare(middle.background.topRightRadius, 0);
            compare(last.background.topLeftRadius, 0);
            compare(last.background.topRightRadius, 8);
            tryCompare(middle, "x", first.width);
            const pixels = grabImage(scene);
            compare(pixels.pixel(row.x, row.y), scene.color);
            verify(pixels.pixel(row.x + middle.x, row.y) !== scene.color);
            verify(pixels.pixel(row.x + last.x - 1, row.y + row.height - 1) !== scene.color);
            compare(pixels.pixel(row.x + row.width - 1, row.y), scene.color);
        }

        function test_hiddenAndSeparatedControls() {
            middleVisible = false;
            const last = profiles.itemAt(1);
            tryCompare(last, "x", first.width);
            verify(first.joinsRight && last.joinsLeft);
            separator.visible = true;
            tryCompare(last, "x", first.width + separator.width);
            verify(!first.joinsRight && !last.joinsLeft);
            compare(last.background.bottomLeftRadius, 8);
        }

        function test_spacingSeparatesControls() {
            row.spacing = 4;
            const middle = profiles.itemAt(0);
            tryCompare(middle, "x", first.width + row.spacing);
            compare(first.background.topRightRadius, 8);
            compare(middle.background.topLeftRadius, 8);
        }

        function test_rtlAndSquareTheme() {
            const last = profiles.itemAt(1);
            row.layoutDirection = Qt.RightToLeft;
            tryCompare(last, "x", 0);
            compare(last.background.bottomLeftRadius, 8);
            compare(first.background.bottomRightRadius, 8);
            compare(first.background.bottomLeftRadius, 0);
            tokens.radius = 0;
            compare(first.background.bottomRightRadius, 0);
            compare(last.background.bottomLeftRadius, 0);
        }

        function test_buttonsKeepIndependentInput() {
            const middle = profiles.itemAt(0);
            mousePress(middle);
            verify(middle.down && !first.down);
            compare(middle.background.bottomRightRadius, 0);
            mouseRelease(middle);
            compare(clicks, 1);
            first.forceActiveFocus(Qt.TabFocusReason);
            verify(first.activeFocus);
            keyClick(Qt.Key_Space);
            compare(clicks, 2);
        }
    }
}
