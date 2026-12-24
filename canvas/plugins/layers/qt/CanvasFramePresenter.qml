pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Phenix.Canvas
import "../../frame-ui/qt" as FrameUi

Item {
    id:presenter
    required property var services
    required property var chrome
    readonly property string viewportType:"phenix.layers.viewport-frame"
    property var rows:[]
    property var captured:({})
    property var placementPoint:null
    property rect placementArea
    property var editingFrame:null
    readonly property var bookmarks:(services.savedDestinations||[]).filter(row=>row.provider==="canvas.viewport"&&row.schema===1)
    function refresh(){
        rows=(services.frameRows(viewportType)||[]).map(row=>Object.assign({},row,
            {rect:[0,0,row.payload.width,row.payload.height]}))
    }
    Component.onCompleted:refresh()
    Connections{
        target:presenter.services
        function onExtensionSceneChanged(){presenter.refresh()}
    }
    readonly property var providers:[{id:viewportType,rows:rows,
        component:Qt.resolvedUrl("ViewportFrameView.qml"),minSize:_=>[72,56],
        initialProperties:()=>({services:presenter.services,chrome:presenter.chrome})}]
    readonly property var indexTypes: [{id:"phenix.layers.canvas-frame", label:qsTr("Drawing board")},
        {id:viewportType,label:qsTr("Viewport"),portable:false}]
    readonly property var actions: [{id:"newDrawingBoard",order:0,label:qsTr("Drawing board"),
            contextLabel:qsTr("Draw a board"),buttonLabel:qsTr("Draw")},
        {id:"newViewport",order:5,label:qsTr("Viewport"),contextLabel:qsTr("Add viewport…")}]
    function invokeAction(id,area,point) {
        if(id==="newDrawingBoard")return chrome.openTool("phenix.layers.frame")
        if(id!=="newViewport")return false
        return showSourcePicker(area,point,null)
    }
    function showSourcePicker(area,point,frame){
        // The sidebar temporarily reduces the usable scene while the
        // source picker is open. Place into the area it will leave behind.
        placementArea=area?.width>0?area:chrome.viewArea
        captured=services.captureViewport(placementArea)
        placementPoint=point?{x:point.x,y:point.y}:null
        editingFrame=frame
        chrome.showPanel(viewportPanel)
        return true
    }
    function frameContextChoices(hit){
        if(hit.type!==viewportType)return []
        const row=rows.find(r=>r.id===hit.id)
        return row?.payload?.target?[{id:"open-source",label:qsTr("Open source")},
            {id:"change-source",label:qsTr("Change source…")}]:[]
    }
    function invokeFrameContext(action,hit){
        const row=rows.find(r=>r.id===hit.id&&r.context===hit.context)
        if(!row)return
        if(action==="open-source")services.openViewport(row.payload.target,chrome.viewArea)
        else if(action==="change-source")showSourcePicker(chrome.viewArea,null,row)
    }
    function addViewport(target,name){
        const area=placementArea
        const width=Math.min(area.width*0.48,350)
        const height=width/Math.max(0.65,Math.min(2.4,target.size[0]/target.size[1]))
        const screen=placementPoint ? {
            x:Math.max(area.x+8,Math.min(placementPoint.x,area.x+area.width-width-8)),
            y:Math.max(area.y+44,Math.min(placementPoint.y,area.y+area.height-height-8))
        } : {x:area.x+area.width-width-28,y:area.y+64}
        if(editingFrame&&editingFrame.context!==services.extensionContextKey())
            return {ok:false,error:qsTr("The page changed. Select the viewport again.")}
        const input=editingFrame?{op:"retarget_viewport",object:editingFrame.id,target}
            :{op:"add_viewport",target,name,screen,width}
        const result=services.actionResult("phenix.layers.manage",input)
        if(result.ok)chrome.hidePanel()
        return result
    }
    Component {
        id:viewportPanel
        ColumnLayout {
            id:panel
            objectName:"viewportCreationPanel"
            spacing:8
            property string error:""
            property string previewKey:""
            property string previewStatus:"loading"
            function requestThumbnail(){
                const target=source.model[source.currentIndex]?.payload
                if(!target?.page_id)return
                const result=presenter.services.requestViewportPreview(
                    presenter.services.extensionContextKey(),"source-picker",target)
                previewKey=result.key||""
                if(result.status==="busy"){thumbTimer.restart();return}
                previewStatus=result.status
                if(result.status==="ready")thumb.frame=result.frame
            }
            Timer{id:thumbTimer;interval:120;onTriggered:panel.requestThumbnail()}
            Connections{
                target:presenter.services
                function onViewportPreviewReady(key,frame,status){
                    if(key!==panel.previewKey)return
                    if(status==="stale"){thumbTimer.restart();return}
                    panel.previewStatus=status
                    if(status==="ready")thumb.frame=frame
                }
            }
            RowLayout {
                Layout.fillWidth:true
                Label{text:presenter.editingFrame?qsTr("Change source"):qsTr("Viewport");font.pixelSize:23;Layout.fillWidth:true}
                FrameUi.VectorAction {symbol: "close"; iconColor: presenter.chrome.text;Accessible.name:qsTr("Close");onClicked:presenter.chrome.hidePanel()}
            }
            Label {
                Layout.fillWidth:true;wrapMode:Text.Wrap;color:presenter.chrome.secondaryText
                text:qsTr("Show a live, read-only view of another part of this notebook.")
            }
            Label{Layout.topMargin:8;text:qsTr("Source");font.weight:Font.DemiBold}
            ComboBox {
                id:source
                objectName:"viewportSourcePicker"
                Layout.fillWidth:true
                textRole:"label"
                model:(presenter.editingFrame?[{label:qsTr("Existing source"),payload:presenter.editingFrame.payload.target}]:[])
                    .concat([{label:qsTr("Current view"),payload:presenter.captured}],presenter.bookmarks)
                onCurrentIndexChanged:{
                    panel.previewKey="";panel.previewStatus="loading";thumb.frame=undefined;thumbTimer.restart()
                }
                Component.onCompleted:thumbTimer.start()
            }
            Rectangle {
                Layout.fillWidth:true
                Layout.preferredHeight:110
                color:presenter.chrome.surface
                radius:6
                Accessible.name:qsTr("Source preview")
                CanvasPreviewImage{id:thumb;objectName:"viewportSourceThumbnail";anchors.fill:parent;anchors.margins:4}
                Label{
                    anchors.centerIn:parent
                    visible:!thumb.hasFrame
                    text:panel.previewStatus==="missing"?qsTr("Source unavailable"):qsTr("Loading preview…")
                    color:presenter.chrome.secondaryText
                    font.pixelSize:12
                }
            }
            TextField {
                id:frameName
                objectName:"viewportFrameName"
                visible:!presenter.editingFrame
                Layout.fillWidth:true;placeholderText:qsTr("Name (optional)");maximumLength:72
                onAccepted:createViewport.clicked()
            }
            Button {
                id:createViewport
                objectName:"createViewportFrame"
                Layout.alignment:Qt.AlignRight;highlighted:true;text:presenter.editingFrame?qsTr("Apply"):qsTr("Add viewport")
                implicitHeight:presenter.chrome.touchTarget
                leftPadding:16;rightPadding:16
                background:Rectangle{
                    radius:8
                    color:Qt.rgba(presenter.chrome.accent.r,presenter.chrome.accent.g,presenter.chrome.accent.b,
                        !createViewport.enabled?0.04:createViewport.down?0.30:createViewport.hovered?0.22:0.16)
                    border.width:createViewport.visualFocus?2:1
                    border.color:Qt.rgba(presenter.chrome.accent.r,presenter.chrome.accent.g,presenter.chrome.accent.b,
                        createViewport.visualFocus?0.95:createViewport.enabled?0.56:0.16)
                }
                enabled:!!source.model[source.currentIndex]?.payload?.page_id&&panel.previewStatus!=="missing"&&(!presenter.editingFrame||source.currentIndex>0)
                onClicked:{
                    const row=source.model[source.currentIndex]
                    const result=presenter.addViewport(row.payload,frameName.text.trim()||
                        (source.currentIndex>0?row.label:qsTr("Viewport")))
                    if(!result.ok)panel.error=result.error||qsTr("Could not create the viewport.")
                }
            }
            Label{Layout.fillWidth:true;visible:!!panel.error;text:panel.error;wrapMode:Text.Wrap}
            Item{Layout.fillHeight:true}
        }
    }
}
