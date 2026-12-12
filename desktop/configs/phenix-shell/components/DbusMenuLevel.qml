import QtQuick
import QtQuick.Layouts
import Quickshell
import qs.components
import qs.services

DashboardScrollArea {
    id: root

    required property var menuHandle
    property bool cascades: false
    property var currentChild: null
    signal openSubmenu(var handle, string title, real entryY, bool byKey)
    signal trigger(var entry)

    readonly property real naturalHeight: entriesColumn.implicitHeight
    readonly property var entries: opener.children?.values || []
    contentSpacing: 0

    function enabledRows() {
        const rows = [];
        for (let i = 0; i < repeater.count; ++i) {
            const row = repeater.itemAt(i);
            if (!row?.modelData.isSeparator && row?.item?.enabled) rows.push(row.item);
        }
        return rows;
    }

    function focusRow(button) {
        button.forceActiveFocus(Qt.TabFocusReason);
        const viewport = contentItem;
        if (!viewport) return;
        const top = button.mapToItem(viewport.contentItem, 0, 0).y;
        const bottom = top + button.height;
        if (top < viewport.contentY)
            viewport.contentY = top;
        else if (bottom > viewport.contentY + viewport.height)
            viewport.contentY = bottom - viewport.height;
    }

    function focusBoundary(last) {
        const rows = enabledRows();
        if (!rows.length) return false;
        focusRow(rows[last ? rows.length - 1 : 0]);
        return true;
    }

    function focusEntry(handle) {
        const button = enabledRows().find(row => row.entry === handle);
        if (!button) return false;
        focusRow(button);
        return true;
    }

    function focusAdjacent(current, delta) {
        const rows = enabledRows();
        if (!rows.length) return;
        const index = rows.indexOf(current);
        if (index >= 0)
            focusRow(rows[(index + delta + rows.length) % rows.length]);
    }

    // Keep parent openers alive as long as a child is shown; the provider owns those handles.
    QsMenuOpener {
        id: opener
        menu: root.menuHandle
    }

    ColumnLayout {
        id: entriesColumn
        Layout.fillWidth: true
        spacing: Config.spacing.xxs

        Repeater {
            id: repeater
            model: root.entries

            delegate: Loader {
                id: row
                required property var modelData

                Layout.fillWidth: true
                sourceComponent: modelData.isSeparator ? separator : action

                Component {
                    id: separator
                    Rectangle {
                        implicitHeight: 1
                        color: Config.styling.bg4
                    }
                }

                Component {
                    id: action
                    DashboardListRow {
                        id: button
                        readonly property var entry: row.modelData
                        readonly property bool menuCheckable: entry.buttonType !== QsMenuButtonType.None
                        readonly property bool selected: menuCheckable && entry.checkState !== Qt.Unchecked

                        objectName: "trayMenu:" + title
                        minimumRowHeight: 31
                        verticalPadding: 2
                        titleSize: 13
                        title: entry.text
                        enabled: entry.enabled
                        active: root.currentChild === entry
                        opacity: enabled ? 1 : 0.48
                        iconSource: entry.icon || ""
                        tintIconSource: String(iconSource).includes("-symbolic")
                        iconSlotWidth: 18
                        iconSize: 15
                        status: !selected ? "" : entry.checkState === Qt.PartiallyChecked ? "−"
                            : entry.buttonType === QsMenuButtonType.RadioButton ? "●" : "✓"
                        statusColor: Config.styling.primaryAccent
                        Accessible.role: Accessible.MenuItem
                        Accessible.checkable: menuCheckable
                        Accessible.checked: selected
                        accessibleName: title
                        accessibleDescription: entry.hasChildren ? qsTr("Open submenu") : ""

                        accessory: entry.hasChildren ? details : null

                        Component {
                            id: details
                            Icon {
                                implicitSize: 14
                                objectName: "traySubmenuChevron"
                                iconName: "go-next-symbolic"
                                color: Config.styling.text1
                            }
                        }

                        Timer {
                            interval: 220
                            running: root.cascades && button.enabled && button.visible && button.hovered && button.entry.hasChildren
                            onTriggered: root.openSubmenu(button.entry, button.title, button.mapToItem(root, 0, 0).y, false)
                        }

                        function openChild(byKey) {
                            root.openSubmenu(entry, title, mapToItem(root, 0, 0).y, byKey);
                        }

                        Keys.onUpPressed: event => { event.accepted = true; root.focusAdjacent(button, -1); }
                        Keys.onDownPressed: event => { event.accepted = true; root.focusAdjacent(button, 1); }
                        Keys.onPressed: event => {
                            if (event.key === Qt.Key_Home || event.key === Qt.Key_End) {
                                event.accepted = true;
                                root.focusBoundary(event.key === Qt.Key_End);
                            }
                        }
                        Keys.onRightPressed: event => {
                            if (entry.hasChildren) { event.accepted = true; openChild(true); }
                        }
                        Keys.onReturnPressed: event => {
                            event.accepted = true;
                            if (!event.isAutoRepeat) {
                                if (entry.hasChildren) openChild(true);
                                else root.trigger(entry);
                            }
                        }

                        onClicked: {
                            if (entry.hasChildren) openChild(visualFocus);
                            else root.trigger(entry);
                        }
                    }
                }
            }
        }

        Text {
            Layout.fillWidth: true
            visible: root.entries.length === 0
            text: qsTr("No actions available")
            color: Config.styling.text1
            font.pixelSize: 12
            topPadding: Config.spacing.xs
            bottomPadding: Config.spacing.xs
        }
    }
}
