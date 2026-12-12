import QtQuick
import QtTest
import "../../animations" as Animations

Item {
    width: 300
    height: 100

    Animations.TransitionListCoordinator {
        id: coordinator
    }

    ListView {
        id: results
        anchors.fill: parent
        model: coordinator.model
        delegate: Text {
            required property var payload
            width: 300
            height: 40
            text: payload?.title || ""
        }
    }

    TestCase {
        name: "LauncherVisualModel"
        when: windowShown

        function test_sameKeyUpdatesVisibleTitleAndActions() {
            failOnWarning(/Can't assign to existing role 'payload'/);
            coordinator.applySnapshot([
                {key: "result", payload: {title: "Old network status", actions: [{id: "connect"}]}}
            ], {inputText: "wifi"});
            tryCompare(results, "count", 1);
            results.forceLayout();
            const row = results.itemAtIndex(0);
            verify(row !== null);
            compare(row.text, "Old network status");

            coordinator.applySnapshot([
                {key: "result", payload: {title: "New network status", actions: [{id: "disconnect"}]}}
            ], {inputText: "wifi"});
            tryCompare(row, "text", "New network status");
            compare(row.payload.actions[0].id, "disconnect");
            compare(results.itemAtIndex(0), row);
        }
    }
}
