import QtQuick
import QtQuick.Controls
import QtQuick.Shapes

ListView {
    id:list
    CanvasPenScroll {parent:list;viewport:list}
}
