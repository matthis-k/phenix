import QtQuick
import Phenix.Canvas

// A button on the page that picks up the stamp.
Item {
    id: stamp
    required property var services
    required property var chrome
    VectorAction {
        objectName: "pickUpStamp"
        symbol: "add"
        iconColor: stamp.chrome.text
        x: stamp.width - width - 12
        y: stamp.height / 2
        onClicked: stamp.chrome.openTool("external.test.stamp")
    }
}
