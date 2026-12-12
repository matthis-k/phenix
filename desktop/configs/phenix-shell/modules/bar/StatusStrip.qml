import QtQuick
import QtQuick.Layouts
import "../../components/StyleSelection.js" as Styles

Rectangle {
    id: root

    default property alias cells: row.data
    property string requestedStyle: "underline"
    property int shapeRadius: 0
    property int unit: 4

    readonly property string effectiveStyle: Styles.resolve(
        "status.indicator", requestedStyle, { radius: shapeRadius, unit: unit })

    implicitWidth: row.implicitWidth
    implicitHeight: row.implicitHeight
    radius: effectiveStyle === "terminal" ? 0 : Math.min(unit, shapeRadius, height / 2)

    // One background owns the silhouette, even while the bar changes width.
    RowLayout {
        id: row
        anchors.fill: parent
        spacing: 0
    }
}
