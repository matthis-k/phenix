pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls.Basic as Controls
import QtQuick.Layouts
import "FocusRows.js" as FocusRows
import "Paint.js" as Paint

Controls.ScrollView {
    id: list

    // [{ title?, rows: [{ id, label, description?, icon?, enabled?,
    //   checkable?, checked?, shortcut?, submenu?, separator? }] }]
    property var sections: []
    property real minimumTarget: PhenixConfig.controlHeight
    property string rowObjectName: ""
    property int actionRole: Accessible.MenuItem
    property bool wrapTab: false
    property bool flatRows: false
    property bool penActivation: false
    property real titlePixelSize: 14
    property Item paletteAnchor
    property Tones tones: Paint.scopeSurface(paletteAnchor ?? list)?.tones ?? PhenixConfig.tones
    readonly property real naturalHeight: stack.implicitHeight
    signal actionRequested(string actionId)

    clip: true
    contentWidth: availableWidth
    implicitHeight: naturalHeight
    Controls.ScrollBar.horizontal.policy: Controls.ScrollBar.AlwaysOff

    function actionRows() {
        const rows = []
        for (let i = 0; i < groups.count; ++i) {
            const group = groups.itemAt(i)
            if (!group) continue
            for (let j = 0; j < group.entries.count; ++j) {
                const entry = group.entries.itemAt(j)?.item
                if (entry?.enabled && entry.visible && entry.actionId !== undefined)
                    rows.push(entry)
            }
        }
        return rows
    }

    function focusAction(actionId = "", last = false) {
        const rows = actionRows()
        const target = rows.find(row => row.actionId === actionId) || FocusRows.boundary(rows, last)
        if (target) { target.forceActiveFocus(Qt.TabFocusReason); return true }
        return false
    }

    function moveFocus(current, direction) {
        FocusRows.adjacent(actionRows(), current, direction)
            ?.forceActiveFocus(direction < 0 ? Qt.BacktabFocusReason : Qt.TabFocusReason)
    }

    function reveal(item) {
        const viewport = contentItem as Flickable
        if (!viewport) return
        const p = item.mapToItem(viewport.contentItem, 0, 0)
        viewport.contentY = FocusRows.scrollOffset(p.y, item.height, viewport.contentY,
            viewport.height, viewport.contentHeight, viewport.originY)
    }

    ColumnLayout {
        id: stack
        width: list.availableWidth
        spacing: PhenixConfig.layout.itemStack

        Repeater {
            id: groups
            model: list.sections

            delegate: ColumnLayout {
                id: group
                required property var modelData
                property alias entries: actions
                Layout.fillWidth: true
                spacing: 0
                Controls.Label {
                    textFormat: Text.PlainText
                    visible: text !== ""
                    Layout.fillWidth: true
                    leftPadding: PhenixConfig.layout.rowInset
                    bottomPadding: PhenixConfig.layout.textPair
                    text: group.modelData.title || ""
                    color: list.tones.text
                    font.weight: Font.DemiBold
                    elide: Text.ElideRight
                    Accessible.role: Accessible.Heading
                }
                Repeater {
                    id: actions
                    model: group.modelData.rows || []
                    delegate: Loader {
                        id: entry
                        required property int index
                        required property var modelData
                        Layout.fillWidth: true
                        sourceComponent: modelData.separator ? divider : action
                        Component {
                            id: divider
                            Item {
                                implicitHeight: PhenixConfig.layout.itemStack * 2 + 1
                                Rectangle {
                                    width: parent.width; height: 1
                                    anchors.verticalCenter: parent.verticalCenter
                                    color: list.tones.groove
                                }
                            }
                        }
                        Component {
                            id: action
                            ActionRow {
                                id: button
                                readonly property string actionId: String(entry.modelData.id)
                                objectName: entry.modelData.objectName || list.rowObjectName || "action:" + actionId
                                tones: list.tones
                                minimumTarget: list.minimumTarget
                                flat: list.flatRows
                                penActivation: list.penActivation
                                titlePixelSize: list.titlePixelSize
                                text: entry.modelData.label
                                description: entry.modelData.description || ""
                                glyph: entry.modelData.icon || ""
                                enabled: entry.modelData.enabled !== false
                                checkable: !!entry.modelData.checkable
                                observedChecked: checkable ? !!entry.modelData.checked : undefined
                                trailingText: entry.modelData.shortcut || ""
                                submenu: !!entry.modelData.submenu
                                joinsAbove: entry.index > 0 && !group.modelData.rows[entry.index - 1]?.separator
                                joinsBelow: entry.index + 1 < actions.count && !group.modelData.rows[entry.index + 1]?.separator
                                Accessible.role: list.actionRole
                                Accessible.focusable: enabled
                                Accessible.description: {
                                    const summary = entry.modelData.accessibleDescription || description
                                        || (submenu ? qsTr("Open submenu") : "");
                                    const hint = trailingText ? qsTr("Shortcut: %1").arg(trailingText) : "";
                                    return summary && hint ? summary + "\n" + hint : summary || hint;
                                }
                                onActiveFocusChanged: if (activeFocus) list.reveal(button)
                                Keys.onUpPressed: list.moveFocus(button, -1)
                                Keys.onDownPressed: list.moveFocus(button, 1)
                                Keys.onPressed: event => {
                                    if (event.key === Qt.Key_Home || event.key === Qt.Key_End) {
                                        event.accepted = true
                                        list.focusAction("", event.key === Qt.Key_End)
                                    } else if (list.wrapTab && (event.key === Qt.Key_Tab || event.key === Qt.Key_Backtab)) {
                                        event.accepted = true
                                        list.moveFocus(button, event.key === Qt.Key_Backtab || (event.modifiers & Qt.ShiftModifier) ? -1 : 1)
                                    }
                                }
                                onClicked: list.actionRequested(actionId)
                            }
                        }
                    }
                }
            }
        }
    }
}
