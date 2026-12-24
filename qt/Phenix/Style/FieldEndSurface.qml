import QtQuick

// Chrome for a control inside the trailing end of a text field. The seam
// against the editable area stays straight; the outer corners share its arc.
Rectangle {
    id: root
    required property Item field
    required property bool highlighted

    readonly property real stroke: field.background?.border?.width ?? 1
    radius: Math.max(0, (field.background?.radius ?? 0) - stroke)
    topLeftRadius: 0
    bottomLeftRadius: 0
    color: highlighted ? field.theme.surface0 : "transparent"
    anchors.fill: parent
    anchors.margins: stroke
    anchors.leftMargin: 0
}
