import QtQuick
import QtQuick.Controls
import QtQuick.Shapes

ScrollView {
    id:view
    property alias penMouseFallback:penScroll.mouseFallback
    ScrollBar.horizontal.policy:ScrollBar.AlwaysOff
    ScrollBar.vertical.policy:ScrollBar.AlwaysOff
    Binding {target:view.contentItem;property:"clip";value:true}
    // Observe at the ScrollView boundary. Its content item can stop
    // delivering synthesized mouse moves once a child control grabs.
    CanvasPenScroll {id:penScroll;parent:view;viewport:view.contentItem}
}
