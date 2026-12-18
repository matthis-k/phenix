import QtQuick
import QtQuick.Controls

// A standalone replacement for the wheel. It uses no private shell IDs
// or bundled implementation types and edits the shared parameter state.
Popup {
    id:alternate
    objectName:"exampleToolPopup"
    required property var services
    property string toolId:""
    property var panel:({})
    parent:services.contentItem
    modal:true
    dim:false
    focus:true
    implicitWidth:238
    function openFor(tool,position){
        const model=services.menu(tool)
        if(!model.panel)return false
        toolId=tool
        panel=model.panel
        const local=parent.mapFromItem(null,position.x,position.y)
        x=Math.max(8,Math.min(parent.width-width-8,local.x-width/2))
        y=Math.max(8,Math.min(parent.height-height-8,local.y-height/2))
        open()
        return true
    }
    contentItem:Column {
        spacing:8
        Label{text:qsTr("Alternative tool popup")}
        Label{text:qsTr("Opacity: %1").arg(Math.round((panel.values?.opacity||0)*100)+"%")}
        Button {
            objectName:"exampleHalfOpacity"
            text:qsTr("Set opacity to 50%")
            enabled:panel.values?.opacity!==undefined
            onClicked:if(services.applyParameter(toolId,"opacity",.5)){
                panel=services.menu(toolId).panel
                alternate.close()
            }
        }
    }
    background:Rectangle{radius:12;color:services.uiSurface;border.color:services.uiOutline}
}
