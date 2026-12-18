import QtQuick
import QtQuick.Controls

Rectangle {
    id:alternate
    objectName:"exampleSidebar"
    required property var services
    readonly property bool usesNarrowApi:typeof services.toolMenu==="function"&&
        typeof services.activateTool==="function"&&typeof services.sidebarLayouts==="undefined"&&
        typeof services.quickParameters==="undefined"
    width:118
    height:services.height
    x:services.dockX>0.5?services.width-width:0
    color:services.uiSurface
    Column {
        anchors.fill:parent
        anchors.margins:6
        spacing:4
        Label {
            text:qsTr("Example sidebar")
            width:parent.width
            wrapMode:Text.WordWrap
        }
        ToolButton {
            objectName:"exampleSidebarAddLayer"
            width:parent.width
            visible:services.tools.some(tool=>tool.id==="phenix.layers.manage")
            text:qsTr("Add layer")
            onClicked:{
                const tool="phenix.layers.manage"
                const menu=services.toolMenu(tool)
                const action=menu.rows_panel?.actions?.[0]
                if(action)services.invokeToolAction(tool,action)
            }
        }
        // A custom author chooses whether to render the shared pinned
        // families, the tool inventory, or both. Keep these slots separate.
        Repeater {
            model:services.dockTools()
            ToolButton {
                required property var modelData
                objectName:"exampleSidebarPin-"+modelData.id
                width:parent.width
                text:modelData.group?.compact_label||modelData.group?.label||modelData.label
                enabled:modelData.gesture
                onClicked:services.activateTool(modelData.id)
            }
        }
        Repeater {
            model:services.tools.filter(tool=>tool.gesture).filter(tool=>tool.palette_foreground).slice(0,6)
            ToolButton {
                required property var modelData
                objectName:"exampleSidebarTool-"+modelData.id
                width:parent.width
                text:modelData.label
                checked:services.activeTool===modelData.id
                onClicked:services.activateTool(modelData.id)
            }
        }
    }
}
