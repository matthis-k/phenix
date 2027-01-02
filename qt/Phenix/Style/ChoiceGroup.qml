pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

// One choice out of a few, all of them in sight. Use a list or a menu for
// long or open-ended sets. The group reports a choice and never changes
// currentIndex itself, so a binding to the real value stays in charge.
ColumnLayout {
    id: root
    property var model: []
    property int currentIndex: -1
    property string textRole: "label"
    property string valueRole: "value"
    // 0 picks as many per row as fit, keeping the rows even.
    property int columns: 0
    property real minimumCellWidth: 72
    property real touchTarget: PhenixConfig.controlHeight
    property Tones tones: Metrics.tones
    property string objectNamePrefix: ""
    // Optional picture above each label. It reads `parent.choiceIndex`.
    property Component preview: null
    property real previewHeight: 44
    readonly property var currentValue: valueAt(currentIndex)
    signal activated(int index)
    signal hoveredChoice(int index)
    // Entering a cell can be reported before leaving the previous one.
    property int hoveredIndex: -1
    onHoveredIndexChanged: hoveredChoice(hoveredIndex)

    readonly property int count: model?.length ?? 0
    readonly property int perRow: {
        const fit = columns > 0 ? columns
            : Math.max(1, Math.min(count, Math.floor(Math.max(width, minimumCellWidth) / minimumCellWidth)));
        return Math.max(1, Math.ceil(count / Math.max(1, Math.ceil(count / fit))));
    }
    function textAt(index) {
        const choice = model?.[index];
        return choice === undefined ? "" : typeof choice === "object" ? String(choice[textRole] ?? "") : String(choice);
    }
    function valueAt(index) {
        const choice = model?.[index];
        return typeof choice === "object" && choice !== null ? choice[valueRole] : choice;
    }
    spacing: PhenixConfig.spacingUnit / 2
    // Nested layouts stretch by default. Choices keep their own height.
    Layout.fillHeight: false
    Accessible.role: Accessible.Grouping

    Repeater {
        model: Math.ceil(root.count / root.perRow)
        delegate: ControlGroup {
            id: row
            required property int index
            Layout.fillWidth: true; Layout.fillHeight: false
            // A short last row keeps the cell width of the rows above it.
            readonly property int cells: Math.max(0, Math.min(root.perRow, root.count - index * root.perRow))
            Layout.maximumWidth: cells >= root.perRow ? Infinity
                : cells * (root.width + columnSpacing) / root.perRow - columnSpacing
            joinMode: "joined"
            outerRadius: 12
            Repeater {
                model: row.cells
                delegate: Button {
                    id: cell
                    required property int index
                    readonly property int choiceIndex: row.index * root.perRow + index
                    readonly property bool selected: choiceIndex === root.currentIndex
                    objectName: root.objectNamePrefix === "" ? "" : root.objectNamePrefix + choiceIndex
                    text: root.textAt(choiceIndex)
                    Layout.fillWidth: true; Layout.fillHeight: true
                    Layout.preferredWidth: 1; Layout.minimumWidth: 0
                    leftPadding: 6; rightPadding: 6; topPadding: 6; bottomPadding: 6
                    implicitHeight: Math.max(root.touchTarget, implicitContentHeight + topPadding + bottomPadding)
                    Accessible.role: Accessible.RadioButton
                    Accessible.name: text
                    Accessible.checkable: true
                    Accessible.checked: selected
                    background: Surface {
                        tones: root.tones
                        color: cell.selected || cell.down ? root.tones.control
                            : cell.hovered ? root.tones.card : root.tones.window
                        border.color: cell.selected || cell.visualFocus ? root.tones.accent : root.tones.border
                        border.width: cell.selected ? 2 : 1
                        MotionColorBehavior on color {}
                    }
                    contentItem: ColumnLayout {
                        spacing: 4
                        opacity: cell.enabled ? 1 : .45
                        Loader {
                            active: root.preview !== null
                            visible: active
                            Layout.fillWidth: true
                            Layout.preferredHeight: root.previewHeight
                            sourceComponent: root.preview
                            readonly property int choiceIndex: cell.choiceIndex
                        }
                        Label {
                            Layout.fillWidth: true
                            text: cell.text
                            color: root.tones.text
                            font.pixelSize: 13
                            font.weight: cell.selected ? Font.Medium : Font.Normal
                            horizontalAlignment: Text.AlignHCenter
                            wrapMode: Text.WordWrap; maximumLineCount: 2; elide: Text.ElideRight
                        }
                    }
                    onClicked: root.activated(choiceIndex)
                    onHoveredChanged: if (hovered) root.hoveredIndex = choiceIndex; else if (root.hoveredIndex === choiceIndex) root.hoveredIndex = -1
                    TapHandler {
                        acceptedDevices: PointerDevice.Stylus | PointerDevice.Airbrush
                        acceptedPointerTypes: PointerDevice.Pen | PointerDevice.Eraser
                        gesturePolicy: TapHandler.DragThreshold
                        onTapped: cell.click()
                    }
                }
            }
        }
    }
}
