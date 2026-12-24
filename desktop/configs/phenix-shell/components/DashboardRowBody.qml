import QtQuick
import QtQuick.Layouts
import qs.services

Item {
    id: root

    // Inline details share the header's card; a trailing section closes it.
    property bool followsHeader: false
    property bool followedByAnotherBlock: false
    default property alias content: column.data
    readonly property real sideInset: Config.spacing.rowInset
    readonly property real topInset: followsHeader ? Config.spacing.textPair : sideInset
    readonly property real bottomInset: followedByAnotherBlock ? 0 : sideInset

    Layout.fillWidth: true
    implicitWidth: column.implicitWidth + sideInset * 2
    implicitHeight: topInset + column.implicitHeight + bottomInset

    SemanticColumn {
        id: column

        anchors.fill: parent
        anchors.leftMargin: root.sideInset
        anchors.rightMargin: root.sideInset
        anchors.topMargin: root.topInset
        anchors.bottomMargin: root.bottomInset
        group: SemanticColumn.Compact
    }
}
