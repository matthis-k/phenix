import QtQuick

Image {
    id:choiceGlyph
    property var presentation:null
    property color ink:"#526173"
    property color accentInk:"#287858"
    width:24;height:24
    source: presentation && presentation.path ? "image://construction-icons/"+Qt.btoa(JSON.stringify([presentation.path,presentation.accent||"",String(ink),String(accentInk)])).split("+").join("-").split("/").join("_").split("=").join("") : ""
    sourceSize.width:144;sourceSize.height:144
    cache:true
    fillMode:Image.PreserveAspectFit
}
