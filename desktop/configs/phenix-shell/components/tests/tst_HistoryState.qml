import QtQuick
import QtTest
import "../HistoryState.js" as History

TestCase {
    name: "HistoryState"

    function test_availabilityAndFlatZero() {
        const zero = [[{x: 1, y: 0}, {x: 2, y: 0}]];
        compare(History.state(false, zero, 0, 5), "unavailable");
        compare(History.state(true, zero, 0, 5), "ready");
        compare(History.state(true, [], 0, 5), "hidden");
        compare(History.state(true, [[]], 0, 5), "collecting");
    }

    function test_ignoresInvalidOutOfWindowAndDuplicateSamples() {
        compare(History.state(true, [[
            {x: -1, y: 5}, {x: 2, y: 10}, {x: 2, y: 11}, {x: 3, y: NaN}
        ]], 0, 5), "collecting");
        compare(History.state(true, [[{x: 1, y: 0}], [{x: 2, y: 0}]], 0, 5), "collecting");
    }
}
