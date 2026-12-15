import QtQuick
import QtQuick.Layouts
import Quickshell
import qs.components
import qs.services
import "../style/Phenix/Style" as Style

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
        const viewport = contentItem as Flickable;
        if (!viewport) return;
        const top = button.mapToItem(viewport.contentItem, 0, 0).y;
        viewport.contentY = Style.FocusRows.scrollOffset(top, button.height, viewport.contentY,
            viewport.height, viewport.contentHeight, viewport.originY);
    }

    function focusBoundary(last) {
        const row = Style.FocusRows.boundary(enabledRows(), last);
        if (!row) return false;
        focusRow(row);
        return true;
    }

    function focusEntry(handle) {
        const button = enabledRows().find(row => row.entry === handle);
        if (!button) return false;
        focusRow(button);
        return true;
    }

    function focusAdjacent(current, delta) {
        const row = Style.FocusRows.adjacent(enabledRows(), current, delta);
        if (row) focusRow(row);
    }

    // Keep parent openers alive as long as a child is shown; the provider owns those handles.
    QsMenuOpener {
        id: opener
        menu: root.menuHandle
    }

    ColumnLayout {
        id: entriesColumn
        Layout.fillWidth: true
        spacing: 0

        Repeater {
            id: repeater
            model: root.entries

            delegate: Loader {
                id: row
                required property var modelData
                required property int index

                Layout.fillWidth: true
                sourceComponent: modelData.isSeparator ? separator : action

                Component {
                    id: separator
                    Item {
                        implicitHeight: Config.spacing.xxs * 2 + 1
                        Rectangle {
                            anchors.verticalCenter: parent.verticalCenter
                            width: parent.width
                            height: 1
                            color: Config.styling.bg4
                        }
                    }
                }

                Component {
                    id: action
                    Style.ActionRow {
                        id: button
                        readonly property var entry: row.modelData
                        readonly property bool menuCheckable: entry.buttonType !== QsMenuButtonType.None
                        readonly property bool selected: menuCheckable && entry.checkState !== Qt.Unchecked

                        objectName: "trayMenu:" + text
                        joinsAbove: row.index > 0 && !root.entries[row.index - 1]?.isSeparator
                        joinsBelow: row.index + 1 < root.entries.length && !root.entries[row.index + 1]?.isSeparator
                        cornerRadius: Config.styling.nestedRadius(Config.styling.shapeRadius, Config.spacing.xs)
                        minimumTarget: 31
                        text: entry.text
                        enabled: entry.enabled
                        branchActive: root.currentChild === entry
                        checkMark: !selected ? "" : entry.checkState === Qt.PartiallyChecked ? "−"
                            : entry.buttonType === QsMenuButtonType.RadioButton ? "●" : "✓"
                        checkable: menuCheckable
                        observedChecked: menuCheckable ? selected : undefined
                        submenu: entry.hasChildren
                        leading: entry.icon ? providerIcon : null
                        submenuChevron: "›" // Independent of the actual cascade direction.

                        Component {
                            id: providerIcon
                            Icon {
                                implicitSize: 15
                                width: implicitSize; height: implicitSize
                                source: button.entry.icon
                                monochrome: String(source).includes("-symbolic")
                            }
                        }

                        Timer {
                            interval: 220
                            running: root.cascades && button.enabled && button.visible && button.hovered && button.entry.hasChildren
                            onTriggered: root.openSubmenu(button.entry, button.text, button.mapToItem(root, 0, 0).y, false)
                        }

                        function openChild(byKey) {
                            root.openSubmenu(entry, text, mapToItem(root, 0, 0).y, byKey);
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
