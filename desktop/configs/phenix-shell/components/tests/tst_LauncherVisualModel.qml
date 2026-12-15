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

        function test_rowSpacingHasNoTrailingGap() {
            coordinator.resetModel();
            coordinator.rowSpacing = 4;
            const a = {key: "a", payload: {title: "A"}, estimatedHeight: 40};
            const b = {key: "b", payload: {title: "B"}, estimatedHeight: 56};
            try {
                for (const hard of [false, true]) {
                    coordinator.hardReplaceSnapshots = hard;
                    coordinator.applySnapshot([a], {inputText: "a"});
                    compare(coordinator.contentHeight, 40);
                    coordinator.applySnapshot([a, b], {inputText: "ab"});
                    compare(coordinator.contentHeight, 100);
                    coordinator.updateMeasuredHeight("a", 48);
                    compare(coordinator.contentHeight, 108);
                    for (let i = 0; i < coordinator.model.count; i++) {
                        const row = coordinator.model.get(i);
                        if (row.key === "b")
                            compare(row.targetY, 52);
                    }
                    coordinator.applySnapshot([b], {inputText: "b"});
                    compare(coordinator.contentHeight, 56);
                    coordinator.applySnapshot([], {inputText: ""});
                    compare(coordinator.contentHeight, 0);
                    coordinator.resetModel();
                }
            } finally {
                coordinator.hardReplaceSnapshots = false;
                coordinator.rowSpacing = 0;
            }
        }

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
