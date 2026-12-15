import QtQuick
import QtQuick.Layouts
import "../../components" as Components
import "../../components/StyleSelection.js" as Styles

Components.JoinedSurface {
    id: root

    default property alias cells: row.data
    property string requestedStyle: "underline"
    property int shapeRadius: 0
    property int unit: 4
    property bool joinsPanel: false

    readonly property string effectiveStyle: Styles.resolve(
        "status.indicator", requestedStyle, { radius: shapeRadius, unit: unit })

    implicitWidth: row.implicitWidth
    implicitHeight: row.implicitHeight
    radius: Math.min(unit, shapeRadius)
    joinsBelow: joinsPanel

    // One background owns the silhouette, even while the bar changes width.
    RowLayout {
        id: row
        anchors.fill: parent
        spacing: 0
    }
}
