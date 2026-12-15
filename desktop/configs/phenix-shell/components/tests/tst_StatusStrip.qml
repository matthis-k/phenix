import QtQuick
import QtQuick.Layouts
import QtTest
import "../../modules/bar" as Bar
import ".." as Components
import "../StyleSelection.js" as Styles

Rectangle {
    id: scene
    color: "#171721"
    width: 440
    height: 165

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
                    stripRadius: strip.capRadius
                    markerRadius: strip.shapeRadius
                    joinsPanel: strip.joinsPanel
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

    Components.JoinedSurface {
        id: pane
        x: strip.x
        y: strip.y + strip.height
        width: strip.width
        height: 100
        color: "#252537"
        radius: strip.radius
        joinsAbove: strip.joinsPanel
        visible: strip.joinsPanel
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
            strip.joinsPanel = false;
            openIndex = -1;
            hoverIndex = -1;
            hasBattery = true;
        }

        function test_joinedPanelKeepsOnlyExposedCorners() {
            strip.joinsPanel = true;
            openIndex = 6;
            verify(waitForRendering(strip));
            let pixels = grabImage(strip);
            for (const x of [0, strip.width - 1]) {
                compare(pixels.pixel(x, 0), scene.color, "exposed top cap");
                verify(pixels.pixel(x, strip.height - 1) !== scene.color, "flush bottom join");
            }
            strip.joinsPanel = false;
            wait(30);
            pixels = grabImage(strip);
            for (const x of [0, strip.width - 1])
                compare(pixels.pixel(x, strip.height - 1), scene.color, "detached bottom cap");
        }

        function test_concentricRadius() {
            compare(Styles.nestedRadius(12, 4), 8);
            compare(Styles.nestedRadius(12, 4, 8), 4);
            compare(Styles.nestedRadius(12, 8, 4), 4);
            compare(Styles.nestedRadius(4, 4), 0);
            compare(Styles.nestedRadius(0, 4), 0);
            compare(Styles.nestedRadius(12, 16), 0);
        }

        function test_paneOwnsOnlyBottomCorners() {
            strip.joinsPanel = true;
            openIndex = 0;
            hoverIndex = 6;
            for (const radius of [12, 0]) {
                strip.shapeRadius = radius;
                wait(40);
                tryCompare(pane, "bottomLeftRadius", Math.min(4, radius));
                const pixels = grabImage(scene);
                for (const x of [strip.x, strip.x + strip.width - 1]) {
                    compare(pixels.pixel(x, strip.y + strip.height), pane.color, "pane top touches tabs");
                    compare(pixels.pixel(x, pane.y + pane.height - 1),
                        radius > 0 ? scene.color : pane.color, "pane bottom follows the theme");
                    if (radius > 0)
                        compare(pixels.pixel(x, strip.y), scene.color, "strip top follows the theme");
                    verify(pixels.pixel(x, strip.y + strip.height - 1) !== scene.color, "no gap at the seam");
                }
            }
        }

        function test_indicatorRadiusFollowsTheme() {
            openIndex = 3;
            const cell = findChild(strip, "cell3");
            const mark = findChild(cell, "statusCellIndicator");
            for (const style of ["underline", "terminal"]) {
                strip.requestedStyle = style;
                for (const radius of [0, 4, 12]) {
                    strip.shapeRadius = radius;
                    compare(mark.radius, radius > 0 ? mark.height / 2 : 0);
                }
            }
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
            compare(strip.radius, 4);
            if (mark.visible) {
                compare(mark.radius, mark.height / 2);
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
