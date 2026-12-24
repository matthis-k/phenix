import QtQuick
import QtQuick.Layouts

import qs.services

ActionButton {
    id: root

    property var graphView: null
    property string seriesName: ""
    property string seriesPrefix: ""
    property string accessibleLabel: ""
    property int contentHorizontalPadding: Config.spacing.xs
    required property color color

    default property alias content: contentRow.children

    readonly property bool effectiveChecked: legendState.checked

    QtObject {
        id: legendState
        property bool checked: false
    }

    // Graph delegates may be rebuilding while the visibility signal is emitted.
    // Read the settled graph once; don't read it inside a visual binding.
    Timer {
        id: refresh
        interval: 0
        repeat: false
        onTriggered: root.updateChecked()
    }

    function scheduleCheckedUpdate() {
        if (refresh)
            refresh.restart()
    }

    function updateChecked() {
        const view = root.graphView
        legendState.checked = !!view && root.seriesNames().some(name => view.isSeriesVisible(name) === true)
    }

    onGraphViewChanged: scheduleCheckedUpdate()
    onSeriesNameChanged: scheduleCheckedUpdate()
    onSeriesPrefixChanged: scheduleCheckedUpdate()
    Component.onCompleted: scheduleCheckedUpdate()

    Connections {
        target: root.graphView
        function onVisibilityChanged() { root.scheduleCheckedUpdate() }
    }

    readonly property color contentColor: Config.styling.textOnAccent

    checkable: false

    implicitHeight: 28
    active: false
    accentColor: root.color
    backgroundColor: root.color
    borderWidth: root.visualFocus ? 2 : 1
    borderColor: root.visualFocus ? Config.styling.primaryAccent : root.color
    fillOpacity: 0
    accessibleName: root.accessibleLabel || root.seriesName || qsTr("Graph series")
    Accessible.role: Accessible.CheckBox
    Accessible.checked: root.effectiveChecked

    function seriesNames() {
        if (!root.graphView)
            return [];
        if (root.seriesPrefix)
            return root.graphView.seriesNames().filter(name => name.startsWith(root.seriesPrefix));
        return root.seriesName ? [root.seriesName] : [];
    }

    function toggleVisibility() {
        if (!root.graphView)
            return;

        const names = root.seriesNames();
        if (names.length === 0)
            return;

        const target = !root.effectiveChecked;
        root.graphView.batch(() => {
            names.forEach(name => root.graphView.setSeriesVisible(name, target));
        });
    }

    onClicked: root.toggleVisibility()

    Rectangle {
        anchors.fill: parent
        z: 0.5
        visible: !root.effectiveChecked
        color: Config.styling.bg0
        opacity: 0.34
        radius: Config.styling.shapeRadius
    }

    contentItem: RowLayout {
        id: contentRow

        z: 1
        anchors.fill: parent
        anchors.leftMargin: root.contentHorizontalPadding
        anchors.rightMargin: root.contentHorizontalPadding
        spacing: Config.spacing.xxs
        opacity: 1
    }
}
