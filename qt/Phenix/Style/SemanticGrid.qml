import QtQuick.Layouts

GridLayout {
    property LayoutMetrics metrics: PhenixConfig.layout
    // A caller chooses what its axes group, never a pixel gap.
    property string rowGroup: "controls"
    property string columnGroup: "controls"

    rowSpacing: metrics.gap(rowGroup)
    columnSpacing: metrics.gap(columnGroup)
}
