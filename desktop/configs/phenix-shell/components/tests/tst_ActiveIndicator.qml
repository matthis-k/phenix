import QtQuick
import QtTest
import ".."

Item {
    width: 140
    height: 100

    Item {
        width: 100
        height: 36

        ActiveIndicator {
            id: chrome
            duration: 0
            thickness: 4
            animationMode: ActiveIndicator.AnimationMode.None
        }
    }

    TestCase {
        name: "ActiveIndicator"
        when: windowShown

        function test_markerStaysInsideCorners() {
            const marker = findChild(chrome, "activeIndicatorMarker");
            for (const radius of [0, 4, 12]) {
                chrome.backgroundRadius = radius;
                for (const side of [ActiveIndicator.Side.Top, ActiveIndicator.Side.Bottom,
                                    ActiveIndicator.Side.Left, ActiveIndicator.Side.Right]) {
                    chrome.side = side;
                    const horizontal = chrome.horizontal;
                    compare(horizontal ? marker.x : marker.y, radius);
                    compare(marker.radius, Math.min(radius, chrome.thickness / 2));
                    compare(horizontal ? marker.width : marker.height,
                        (horizontal ? chrome.width : chrome.height) - radius * 2);
                }
            }
        }
    }
}
