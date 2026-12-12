import QtQuick
import QtQuick.Layouts
import QtTest
import ".."

Item {
    id: scene
    width: 400
    height: 240

    TestCase {
        id: test
        name: "SemanticContainers"
        when: windowShown

        Component {
            id: sample
            SemanticColumn {
                width: 330
                group: SemanticColumn.Sections
                property alias topRow: first
                property alias middleRow: middle
                property alias bottomRow: last
                property alias help: detail
                property alias action: toggle
                SemanticRow {
                    id: first
                    group: SemanticRow.LabelAndAction
                    Layout.fillWidth: true
                    SemanticColumn {
                        group: SemanticColumn.TextPair
                        Layout.fillWidth: true
                        Item { implicitHeight: 20; implicitWidth: 75; Layout.fillWidth: true }
                        Item { id: detail; implicitHeight: 12; implicitWidth: 75; Layout.fillWidth: true }
                    }
                    Item { id: toggle; implicitHeight: 20; implicitWidth: 58 }
                }
                Item { id: middle; implicitHeight: 18; Layout.fillWidth: true }
                Item { id: last; implicitHeight: 20; Layout.fillWidth: true }
            }
        }

        function gap(a, b) { return b.y - a.y - a.height; }

        function test_roleAndVisibility() {
            const c = createTemporaryObject(sample, scene);
            tryCompare(c, "implicitHeight", 106);
            compare(gap(c.topRow, c.middleRow), 16);
            compare(gap(c.middleRow, c.bottomRow), 16);
            compare(c.width - c.action.x - c.action.width, 0);
            c.middleRow.visible = false;
            c.help.visible = false;
            tryCompare(c, "implicitHeight", 56);
            compare(gap(c.topRow, c.bottomRow), 16);
            compare(c.width - c.action.x - c.action.width, 0);
        }

        function test_overridesAndCompactResize() {
            const c = createTemporaryObject(sample, scene);
            c.group = SemanticColumn.Compact;
            tryCompare(c, "implicitHeight", 82);
            c.width = 288;
            c.topRow.gapOverride = 0;
            tryCompare(c.action, "x", 230);
            compare(c.topRow.spacing, 0);
            c.topRow.gapOverride = -1;
            compare(c.topRow.spacing, 12);
            c.gapOverride = 6;
            tryCompare(c, "implicitHeight", 86);
        }
    }
}
