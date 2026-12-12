import QtQuick
import QtQuick.Layouts
import QtTest
import "../../modules/bar" as Bar
import "../StyleSelection.js" as Styles

Item {
    width: 440
    height: 100

    Bar.StatusStrip {
        id: strip
        x: 8
        y: 8
        width: 259
        height: 37
        color: "#313244"
        shapeRadius: 12

        Repeater {
            model: ["Wi-Fi", "BT", "♪", "3", "BAT", "!", "▦"]
            Item {
                required property int index
                required property string modelData
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.preferredWidth: 37
                objectName: "cell" + index
                visible: index !== 4 || tests.hasBattery

                Bar.StatusCellChrome {
                    anchors.fill: parent
                    indicatorStyle: strip.effectiveStyle
                    stripRadius: strip.radius
                    leadingEdge: parent.index === 0
                    trailingEdge: parent.index === 6
                    open: parent.index === tests.openIndex
                    hovered: parent.index === tests.hoverIndex
                    accent: "#a6e3a1"
                    focusColor: "#89b4fa"
                    hoverFill: "#45475a"
                    pressFill: "#585b70"
                }

                Text {
                    anchors.centerIn: parent
                    text: parent.modelData
                    color: parent.index === 2 ? "#f5a9bd" : "#cdd6f4"
                }
            }
        }
    }

    TestCase {
        id: tests
        name: "StatusStrip"
        when: windowShown
        property int openIndex: -1
        property int hoverIndex: -1
        property bool hasBattery: true

        function init() {
            strip.width = 259;
            strip.requestedStyle = "underline";
            strip.shapeRadius = 12;
            openIndex = -1;
            hoverIndex = -1;
            hasBattery = true;
        }

        function test_auto_data() {
            return [
                {tag: "square", radius: 0, expected: "terminal"},
                {tag: "slightly rounded", radius: 4, expected: "terminal"},
                {tag: "rounded", radius: 8, expected: "underline"},
                {tag: "more rounded", radius: 12, expected: "underline"}
            ];
        }

        function test_auto(data) {
            strip.requestedStyle = "auto";
            strip.shapeRadius = data.radius;
            compare(strip.effectiveStyle, data.expected);
        }

        function test_autoFollowsThemeChanges() {
            strip.requestedStyle = "auto";
            compare(strip.effectiveStyle, "underline");
            strip.shapeRadius = 4;
            compare(strip.effectiveStyle, "terminal");
            strip.shapeRadius = 8;
            compare(strip.effectiveStyle, "underline");
        }

        function test_ruleIsScopedToStatusIndicator() {
            compare(Styles.resolve("sidebar.slider", "auto", { radius: 0, unit: 4 }), null);
        }

        function test_explicitStyleBeatsAutoAndUnknownFallsBack() {
            strip.shapeRadius = 0;
            compare(strip.effectiveStyle, "underline");
            strip.requestedStyle = "cell";
            compare(strip.effectiveStyle, "cell");
            strip.requestedStyle = "invalid";
            compare(strip.effectiveStyle, "underline");
        }

        function test_edgesAndStates_data() {
            const rows = [];
            for (const style of ["underline", "cell", "terminal"])
                for (const endpoint of [0, 6])
                    rows.push({tag: style + "-" + endpoint, style: style, endpoint: endpoint});
            return rows;
        }

        function test_edgesAndStates(data) {
            strip.requestedStyle = data.style;
            openIndex = data.endpoint;
            hoverIndex = 2;
            if (data.endpoint === 6) {
                strip.width = 392;
                hasBattery = false;
            }
            const opened = findChild(strip, "cell" + openIndex);
            const hovered = findChild(strip, "cell2");
            const neutral = findChild(strip, "cell3");
            verify(waitForRendering(strip));
            const pixels = grabImage(strip);
            compare(pixels.pixel(Math.round(hovered.x + 5), 10), "#45475a");
            compare(pixels.pixel(Math.round(neutral.x + 5), 10), strip.color);
            verify(pixels.pixel(Math.round(opened.x + 5), 10) !== strip.color);
            // The very top and bottom row cannot reveal the window behind an interior join.
            let previous = null;
            for (let i = 0; i < 7; ++i) {
                const cell = findChild(strip, "cell" + i);
                if (!cell.visible)
                    continue;
                if (previous !== null) {
                    verify(Math.abs(previous.x + previous.width - cell.x) <= 1);
                    for (const y of [0, strip.height - 1])
                        compare(pixels.alpha(Math.round(cell.x), y), 255);
                }
                previous = cell;
            }
            const mark = findChild(opened, "statusCellIndicator");
            compare(mark.visible, data.style !== "cell");
            compare(strip.radius, data.style === "terminal" ? 0 : 4);
            if (mark.visible) {
                verify(mark.x >= strip.unit);
                verify(mark.x + mark.width <= opened.width - strip.unit);
                const terminal = data.style === "terminal";
                const innerWidth = opened.width - 2 * strip.unit;
                compare(mark.width, terminal ? innerWidth : Math.min(32, innerWidth));
                compare(mark.height, terminal ? 2 : 3);
                compare(mark.y, terminal ? 0 : 30);
                for (let dy = 0; dy < mark.height; ++dy)
                    compare(pixels.pixel(Math.round(opened.x + opened.width / 2), mark.y + dy), "#a6e3a1");
            }
        }
    }
}
