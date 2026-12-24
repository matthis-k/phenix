import QtQuick
import QtTest
import ".." as Shell

Item {
    id: scene
    width: 400
    height: 130
    property var commits: []

    Shell.LevelSlider {
        id: level
        x: 16
        y: 16
        width: 210
        from: 0
        to: 100
        stepSize: 1
        setPoint: 30
        commitOnRelease: true
        onCommitted: next => {
            scene.commits = [...scene.commits, next];
            setPoint = next;
        }
    }

    Shell.LevelValueEntry {
        id: readout
        x: 245
        y: 16
        slider: level
    }

    TestCase {
        name: "SharedLevelSlider"
        when: windowShown

        function init() {
            scene.commits = [];
            level.commitOnRelease = true;
            level.adjustmentTarget = "speakers";
            level.setPoint = 30;
            tryCompare(level, "value", 30);
        }

        function test_drag_writes_once() {
            const y = level.height / 2;
            mousePress(level, level.width * 0.45, y);
            mouseMove(level, level.width * 0.65, y);
            mouseMove(level, level.width * 0.72, y);
            verify(level.pressed);
            compare(scene.commits.length, 0);
            const staged = level.value;
            mouseRelease(level, level.width * 0.72, y);
            compare(scene.commits, [staged]);
        }

        function test_continuous_drag_commits_while_pressed() {
            level.commitOnRelease = false;
            const y = level.height / 2;
            mousePress(level, level.width * 0.40, y);
            const pressed = scene.commits.length;
            mouseMove(level, level.width * 0.60, y);
            verify(level.pressed);
            verify(scene.commits.length > pressed);
            const first = scene.commits[scene.commits.length - 1];
            compare(level.value, first);
            mouseMove(level, level.width * 0.72, y);
            const moved = scene.commits.length;
            verify(moved > pressed + 1);
            const last = scene.commits[moved - 1];
            mouseRelease(level, level.width * 0.72, y);
            compare(scene.commits.length, moved);
            compare(level.value, last);
        }

        function test_retarget_during_drag_data() {
            return [
                { tag: "release", commitOnRelease: true },
                { tag: "continuous", commitOnRelease: false }
            ];
        }

        function test_retarget_during_drag(data) {
            level.commitOnRelease = data.commitOnRelease;
            const y = level.height / 2;
            mousePress(level, level.width * 0.30, y);
            mouseMove(level, level.width * 0.60, y);
            verify(level.pressed);
            const writes = scene.commits.length;
            verify(data.commitOnRelease ? writes === 0 : writes > 0);
            level.adjustmentTarget = "headset";
            level.setPoint = 75;
            mouseMove(level, level.width * 0.72, y);
            // Returning to the original target does not revive a stale gesture.
            level.adjustmentTarget = "speakers";
            mouseRelease(level, level.width * 0.72, y);
            compare(scene.commits.length, writes);
            compare(level.value, 75);

            level.forceActiveFocus();
            keyClick(Qt.Key_Right);
            compare(scene.commits.length, writes + 1);
            compare(scene.commits[scene.commits.length - 1], 76);
        }

        function test_retarget_cancels_exact_edit() {
            mouseClick(readout);
            const editor = findChild(readout, "exactSliderValue");
            verify(editor.activeFocus);
            editor.text = "57";
            level.adjustmentTarget = "headset";
            level.setPoint = 72;
            compare(readout.editing, false);
            compare(readout.displayText, "72%");
            readout.finishEdit();
            compare(scene.commits, []);
            mouseClick(readout);
            editor.text = "73";
            keyClick(Qt.Key_Return);
            compare(scene.commits, [73]);
        }

        function test_keyboard_and_exact_value() {
            level.forceActiveFocus(Qt.TabFocusReason);
            keyClick(Qt.Key_Right);
            compare(scene.commits, [31]);
            mouseClick(readout);
            const editor = findChild(readout, "exactSliderValue");
            verify(editor.activeFocus);
            editor.text = "57";
            keyClick(Qt.Key_Return);
            compare(scene.commits, [31, 57]);
            compare(readout.displayText, "57%");
        }
    }
}
