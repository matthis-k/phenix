import QtQuick
import QtTest
import "components"

Rectangle {
    width: 120
    height: 110
    color: "#313244"
    Icon { id: symbolic; x: 6; y: 6; width: 32; height: 32; implicitSize: 32; iconName: "network-wireless-symbolic" }
    Icon { id: state; x: 44; y: 6; width: 32; height: 32; implicitSize: 32; iconName: "network-wireless-symbolic"; color: "#a6e3a1" }
    Icon { id: app; x: 82; y: 6; width: 32; height: 32; implicitSize: 32; source: Qt.resolvedUrl("art.svg") }

    Icon {
        id: wide
        x: 6; y: 54; width: 100; height: 44
        implicitSize: 20
        iconName: "network-wireless-symbolic"
    }

    TestCase {
        name: "IconContrast"
        when: windowShown
        function test_wideButtonKeepsSquareGlyph() {
            wait(100);
            const rendered = grabImage(wide);
            let minX = rendered.width, maxX = -1, minY = rendered.height, maxY = -1;
            for (let y = 0; y < rendered.height; ++y) {
                for (let x = 0; x < rendered.width; ++x) {
                    if (rendered.pixel(x, y) !== Qt.color("#a6adc8")) continue;
                    minX = Math.min(minX, x); maxX = Math.max(maxX, x);
                    minY = Math.min(minY, y); maxY = Math.max(maxY, y);
                }
            }
            verify(maxX > minX && maxY > minY);
            verify(Math.abs((maxX - minX) - (maxY - minY)) <= 1);
            verify(Math.abs(minX + maxX - rendered.width + 1) <= 1);
        }

        function test_symbolicStateAndArtwork() {
            wait(100);
            compare(grabImage(symbolic).pixel(10, 10), Qt.color("#a6adc8"));
            compare(grabImage(state).pixel(10, 10), Qt.color("#a6e3a1"));
            state.color = "#f9e2af";
            wait(40);
            compare(grabImage(state).pixel(10, 10), Qt.color("#f9e2af"));
            compare(grabImage(app).pixel(10, 10), Qt.color("#121212"));
            compare(grabImage(app).pixel(22, 10), Qt.color("#663399"));
        }
    }
}
