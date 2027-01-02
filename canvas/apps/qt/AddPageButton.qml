import QtQuick
import QtQuick.Controls

// Tap adds a page like the current one. Holding asks for its size.
RoundButton {
    id:add
    required property var services
    implicitWidth:services.touchTarget;implicitHeight:services.touchTarget
    radius:width/2
    Accessible.name:qsTr("Add a page like this one")
    Accessible.description:qsTr("Press and hold to choose a different page size.")
    background:Rectangle {
        radius:add.radius
        color:add.down?Qt.darker(add.services.uiPrimary,1.15):add.hovered?Qt.lighter(add.services.uiPrimary,1.06):add.services.uiPrimary
        opacity:add.enabled?1:.38
        border.width:add.visualFocus?2:0;border.color:add.services.uiOnSurface
        scale:add.down?.94:1
        Behavior on scale {NumberAnimation{duration:100;easing.type:Easing.OutQuad}}
    }
    contentItem:Item {
        CanvasToolIcon {
            anchors.centerIn:parent
            theme:add.services
            svg:"M 12 4.5 V 19.5 M 4.5 12 H 19.5"
            ink:add.services.uiSurface
        }
    }
    TapHandler {
        acceptedDevices:PointerDevice.Stylus|PointerDevice.Airbrush
        acceptedPointerTypes:PointerDevice.Pen|PointerDevice.Eraser
        gesturePolicy:TapHandler.DragThreshold
        enabled:add.enabled
        onTapped:add.clicked()
        onLongPressed:add.pressAndHold()
    }
}
