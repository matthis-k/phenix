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

        function test_joinedMarkerKeepsItsOwnGeometry() {
            const marker = findChild(chrome, "activeIndicatorMarker");
            const fill = findChild(chrome, "activeIndicatorFill");
            chrome.markerShapeRadius = 12;
            chrome.markerInset = 4;
            for (const side of [ActiveIndicator.Side.Top, ActiveIndicator.Side.Bottom,
                                ActiveIndicator.Side.Left, ActiveIndicator.Side.Right]) {
                chrome.side = side;
                for (const corners of [[12, 0, 0, 12], [0, 0, 0, 0], [0, 12, 12, 0],
                                       [12, 12, 0, 0], [0, 0, 12, 12]]) {
                    chrome.backgroundCorners = corners;
                    chrome.backgroundRadius = Math.max(...corners);
                    compare(fill.paintRadii, corners);
                    compare(chrome.horizontal ? marker.x : marker.y, 12);
                    compare(chrome.horizontal ? marker.width : marker.height,
                        (chrome.horizontal ? chrome.width : chrome.height) - 24);
                    compare(marker.radius, 2);
                }
            }
            chrome.backgroundCorners = null;
            chrome.markerInset = 0;
            chrome.markerShapeRadius = Qt.binding(() => chrome.backgroundRadius);
        }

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
