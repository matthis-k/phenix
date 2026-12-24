import QtQuick
import QtTest
import Phenix.Style as UI

UI.Surface {
    id: scene
    width: 580; height: 224; radius: 0
    fillRole: "window"
    property bool rtl: false
    LayoutMirroring.enabled: rtl
    LayoutMirroring.childrenInherit: true

    UI.ActionList {
        id: list
        x: 16; y: 16; width: 180; height: 190
        sections: [{ title: "Network actions", rows: [
            { id: "trust", label: "Trust this network", shortcut: "Ctrl+Alt+Shift+Page Down", checkable: true, checked: true },
            { id: "open", label: "Open connection details", shortcut: "Ctrl+F10", submenu: true },
            { id: "settings", label: "Drahtlose Netzwerkverbindungen verwalten", shortcut: "F4" }
        ] }]
    }

    SignalSpy { id: spy; target: list; signalName: "actionRequested" }

    TestCase {
        name: "NarrowMenus"
        when: windowShown
        function cleanup() {
            list.width = 180;
            scene.rtl = false;
            spy.clear();
        }
        // ActionRow uses one text column surrounded by optional accessories.
        function textColumn(row) {
            return row.contentItem.children.find(item => item.children.length === 2
                && item.children[0].text === row.text);
        }
        function test_narrowPrimaryLabelSurvives() {
            const row = list.actionRows()[0];
            verify(textColumn(row).width >= 85, "Title received " + textColumn(row).width + " logical pixels");
            compare(row.Accessible.name, "Trust this network");
            verify(row.Accessible.description.includes("Ctrl+Alt+Shift+Page Down"));
        }
        function test_submenuChevronAndPrimaryStayWithinRow() {
            const row = list.actionRows()[1];
            const chevron = findChild(row, "submenuChevron");
            for (const rtl of [false, true]) {
                scene.rtl = rtl;
                for (const width of [132, 180, 236, 400]) {
                    list.width = width;
                    tryCompare(row, "width", width);
                    wait(0);
                    tryVerify(() => {
                        const x = chevron.mapToItem(row, 0, 0).x;
                        return chevron.visible && x >= -0.5 && x + chevron.width <= row.width + 0.5;
                    }, 600, "Chevron does not fit: width=" + width + " rtl=" + rtl);
                    tryVerify(() => textColumn(row).width >= 45, 600, "width=" + width + " rtl=" + rtl);
                }
            }
        }
        function test_onlyOptionalHintHides() {
            const row = list.actionRows()[0];
            const hint = findChild(row, "actionShortcutHint");
            const mark = findChild(row, "actionCheckMark");
            compare(hint.visible, false);
            compare(findChild(list.actionRows()[1], "actionShortcutHint").visible, false);
            verify(mark.visible);
            compare(mark.text, "✓");
            list.width = 224;
            wait(0);
            verify(findChild(list.actionRows()[2], "actionShortcutHint").visible);
            list.width = 485;
            wait(0);
            verify(hint.visible);
            compare(hint.text, "Ctrl+Alt+Shift+Page Down");
            verify(mark.visible);
            list.width = 132;
            wait(0);
            compare(hint.visible, false);
            verify(mark.visible);
            compare(mark.text, "✓");
        }

        function test_resizeKeepsExactKeyboardAction() {
            list.width = 400;
            verify(list.focusAction("trust"));
            const selected = list.actionRows()[0];
            list.width = 132;
            wait(0);
            verify(selected.activeFocus);
            compare(list.actionRows()[0], selected);
            keyClick(Qt.Key_Return);
            compare(spy.count, 1);
            compare(spy.signalArguments[0][0], "trust");
        }
    }
}
