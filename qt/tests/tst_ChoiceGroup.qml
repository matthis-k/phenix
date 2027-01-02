import QtQuick
import QtQuick.Layouts
import QtTest
import Phenix.Style

Item {
    width: 400; height: 300
    ChoiceGroup {
        id: group
        width: 300
        objectNamePrefix: "choice-"
        model: [{label: "Plain", value: "a"}, {label: "Ruled", value: "b"}, {label: "Grid", value: "c"},
            {label: "Hex", value: "d"}, {label: "Dots", value: "e"}]
        columns: 3
        currentIndex: 1
        preview: Component { Text { text: parent?.choiceIndex ?? "" } }
    }
    ChoiceGroup { id: words; width: 300; model: ["One", "Two", "Three"]; minimumCellWidth: 140 }
    ColumnLayout {
        height: 300; width: 200
        ChoiceGroup { id: inLayout; model: ["One", "Two"]; touchTarget: 48; Layout.fillWidth: true }
        Item { Layout.fillHeight: true }
    }
    SignalSpy { id: hovered; target: group; signalName: "hoveredChoice" }
    SignalSpy { id: activated; target: group; signalName: "activated" }

    TestCase {
        name: "ChoiceGroup"
        when: windowShown
        function cell(index) {
            const found = findChild(group, "choice-" + index);
            verify(found, "choice " + index);
            return found;
        }
        function test_choices() {
            compare(group.currentValue, "b");
            verify(cell(1).selected && !cell(0).selected);
            // Rows are as even as the column count allows.
            compare(cell(0).mapToItem(group, 0, 0).y, cell(2).mapToItem(group, 0, 0).y);
            verify(cell(3).mapToItem(group, 0, 0).y > cell(0).mapToItem(group, 0, 0).y);
            // A short last row is not stretched.
            fuzzyCompare(cell(3).width, cell(0).width, 1);
            fuzzyCompare(cell(4).mapToItem(group, 0, 0).x, cell(1).mapToItem(group, 0, 0).x, 1);
            mouseClick(cell(3));
            compare(activated.count, 1);
            compare(activated.signalArguments[0][0], 3);
            // The caller owns the value.
            compare(group.currentIndex, 1);
            group.currentIndex = 3;
            compare(group.currentValue, "d");
            verify(cell(3).selected && !cell(1).selected);
        }
        function test_hoverFollowsTheCell() {
            for (const index of [0, 1])
                cell(index).hoverEnabled = true;
            mouseMove(cell(0));
            mouseMove(cell(1));
            compare(hovered.signalArguments.map(a => a[0]).filter(i => i >= 0), [0, 1]);
            compare(group.hoveredIndex, 1);
            mouseMove(group, group.width - 2, group.height - 2);
            compare(group.hoveredIndex, -1);
        }
        function test_keepsItsHeightInATallLayout() {
            compare(inLayout.height, inLayout.implicitHeight);
            verify(inLayout.height < 60);
        }
        function test_plainStringsAndWidth() {
            compare(words.perRow, 2);
            compare(words.textAt(2), "Three");
            compare(words.valueAt(2), "Three");
            words.model = [];
            compare(words.perRow, 1);
        }
    }
}
