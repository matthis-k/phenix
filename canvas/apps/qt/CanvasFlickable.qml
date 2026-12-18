import QtQuick
import QtQuick.Controls
import QtQuick.Shapes

Flickable {
    id:flick
    CanvasPenScroll {parent:flick;viewport:flick}
}
