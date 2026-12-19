import QtQuick
import QtTest
import ".." as Animations

Item {
    id: scene
    width: 240
    height: 100

    Component {
        id: delegate
        Animations.TransitionListDelegate {
            key: "row"
            rank: 0
            zValue: 0
            payload: ({})
            phase: "leaving"
            readonly property bool delayed: ListView.delayRemove
        }
    }

    TestCase {
        name: "TransitionListDelegate"
        when: windowShown

        function delayedRow() {
            const row = createTemporaryObject(delegate, scene);
            verify(row !== null);
            row.startLeaveAnimation(true);
            verify(row.delayed);
            return row;
        }

        function test_cancelRemoval() {
            const row = delayedRow();
            row.phase = "live";
            verify(!row.delayed);
            verify(!row.removeFallbackTimer.running);
            verify(!row.removing);
            tryCompare(row, "reveal", 1);
        }

        function test_resetVisualState() {
            const row = delayedRow();
            row.finishVisualState();
            verify(!row.delayed);
            verify(!row.removeFallbackTimer.running);
            compare(row.reveal, 1);
        }

        function test_completeRemoval() {
            const row = delayedRow();
            tryCompare(row, "delayed", false);
            compare(row.reveal, 0);
            verify(!row.removeFallbackTimer.running);
        }

        function test_noAnimation() {
            const row = createTemporaryObject(delegate, scene, {animationMode: Animations.TransitionPolicy.Mode.None});
            row.startLeaveAnimation(true);
            verify(!row.delayed);
            compare(row.reveal, 0);
        }
    }
}
