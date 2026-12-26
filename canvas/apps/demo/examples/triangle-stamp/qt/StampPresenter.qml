import QtQuick
import Phenix.Canvas

// A button beside the drawing that stamps a triangle in the middle.
Item {
    id: stamp
    required property var services
    required property var chrome
    VectorAction {
        objectName: "stampTriangle"
        symbol: "add"
        iconColor: stamp.chrome.text
        x: stamp.width - width - 12
        y: stamp.height / 2
        onClicked: stamp.services.actionResult("external.test.stamp", {
            points: [{x: stamp.width / 2, y: stamp.height / 2}]})
    }
}
