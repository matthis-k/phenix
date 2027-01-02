import QtQuick
import QtQuick.Controls
import QtQuick.Shapes

Flow {
    id: root
    property var entries: [] // [label, RGB byte array]
    property var selected: null
    property string objectNamePrefix: "colorSwatch-"
    property real targetSize: 48
    property Tones tones: Metrics.tones
    signal picked(var rgb)
    spacing: 4
    Repeater {
        model: root.entries
        delegate: Button {
            id: swatch
            required property var modelData
            required property int index
            readonly property var rgb: modelData[1]
            readonly property bool chosen: root.selected !== null && JSON.stringify(Array.from(rgb)) === JSON.stringify(Array.from(root.selected))
            objectName: root.objectNamePrefix + index
            width: root.targetSize; height: root.targetSize
            implicitWidth: width; implicitHeight: height
            topInset: 0; bottomInset: 0; leftInset: 0; rightInset: 0
            padding: 0
            Accessible.name: modelData[0]
            Accessible.checkable: true
            Accessible.checked: chosen
            background: Rectangle {
                radius: 6
                color: Qt.rgba(swatch.rgb[0]/255, swatch.rgb[1]/255, swatch.rgb[2]/255, 1)
                border.width: swatch.chosen ? 3 : 1
                border.color: swatch.chosen || swatch.activeFocus ? root.tones.accent : root.tones.border
            }
            contentItem: Item {
                Shape {
                    visible: swatch.chosen
                    anchors.centerIn: parent
                    width: 24; height: 24
                    antialiasing: true
                    ShapePath {
                        strokeWidth: 2; capStyle: ShapePath.RoundCap; joinStyle: ShapePath.RoundJoin
                        strokeColor: swatch.rgb[0] + swatch.rgb[1] + swatch.rgb[2] > 480 ? "#182433" : "white"
                        fillColor: "transparent"
                        PathSvg { path: "M 5.5 12 L 10 16.5 L 19 7.5" }
                    }
                }
            }
            onClicked: root.picked(Array.from(rgb))
            TapHandler {
                acceptedDevices: PointerDevice.Stylus | PointerDevice.Airbrush
                acceptedPointerTypes: PointerDevice.Pen | PointerDevice.Eraser
                onTapped: swatch.clicked()
            }
        }
    }
}
