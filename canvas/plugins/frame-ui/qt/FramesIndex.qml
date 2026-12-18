pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../../frame-ui/qt" as FrameUi

ColumnLayout {
    id:index
    required property var services
    required property var host
    required property var chrome
    required property var closePanel
    required property rect captureArea
    property bool mediaOnly:false
    property bool embedded:false
    property var placements:[]
    property var editRow:null
    property string editError:""
    readonly property bool savedTab:!mediaOnly&&tabs.currentIndex===1
    readonly property var creationActions:mediaOnly
        ? host.actions.filter(a=>a.notebookTab==="media") : host.actions
    readonly property var kinds: {
        const out=Object.create(null)
        for(const descriptor of host.indexTypes)
            if(!mediaOnly||descriptor.notebookTab==="media")out[descriptor.id]=descriptor
        return out
    }
    readonly property var entries: savedTab ? services.savedDestinations : placements
    readonly property var matching: {
        const needle=filter.text.trim().toLocaleLowerCase()
        if(!needle)return entries
        return entries.filter(row=>(displayName(row)+" "+typeName(row)).toLocaleLowerCase().includes(needle))
    }
    spacing:8
    function refresh(){
        if(visible&&!savedTab)placements=services.indexPlacements(Object.keys(kinds))
    }
    function typeName(row){
        if(row.provider==="canvas.viewport")return qsTr("Canvas view")
        if(row.provider==="canvas.page")return qsTr("Page shortcut")
        if(row.provider==="canvas.external")return qsTr("Web link")
        if(row.provider)return host.destinationLabel(row)||qsTr("Saved view")
        const descriptor=kinds[row.type]
        return descriptor?.kinds?.[row.kind]||descriptor?.label||qsTr("Frame")
    }
    function displayName(row){return row.label||row.name||qsTr("%1 %2").arg(typeName(row)).arg(row.id)}
    function startRename(row){
        editRow=row;editError="";newName.text=displayName(row)
        newName.forceActiveFocus();newName.selectAll()
    }
    function saveName(){
        if(!editRow||!newName.text.trim())return
        const caption=newName.text.trim()
        const result=savedTab ? {ok:services.renameSavedDestination(editRow.id,caption)}
            : services.managePlacement(editRow.context,editRow.id,"rename",caption)
        if(result.ok){editRow=null;editError="";refresh()}
        else editError=result.error||qsTr("Could not rename this entry.")
    }
    function duplicate(row){
        editError=""
        const name=qsTr("%1 copy").arg(displayName(row).slice(0,82))
        const result=savedTab ? {ok:services.duplicateSavedDestination(row.id,name)}
            :services.managePlacement(row.context,row.id,"duplicate",name)
        if(result.ok)refresh()
        else editError=result.error||qsTr("Could not duplicate this entry.")
    }
    function startCreation(slot,id){
        editRow=null;editError=""
        index.closePanel()
        host.invokeAction(slot,id,index.captureArea)
    }
    onVisibleChanged:if(visible)refresh()
    onKindsChanged:refresh()
    onSavedTabChanged:{editRow=null;editError="";filter.clear();refresh()}
    Component.onCompleted:refresh()
    Connections {
        target:index.services
        function onExtensionSceneChanged(){index.refresh()}
    }
    RowLayout{
        visible:!index.embedded
        Layout.fillWidth:true
        Label{text:index.mediaOnly?qsTr("Media frames"):qsTr("Frames");font.pixelSize:23;Layout.fillWidth:true}
        FrameUi.VectorAction {symbol: "close"; iconColor: index.chrome.text;Accessible.name:qsTr("Close frames");onClicked:index.closePanel()}
    }
    TabBar{
        id:tabs
        objectName:"framesIndexTabs"
        visible:!index.mediaOnly
        Layout.fillWidth:true
        TabButton{text:qsTr("On this page");objectName:"framePlacementsTab"}
        TabButton{text:qsTr("Saved views");objectName:"frameViewsTab"}
    }
    RowLayout{
        visible:!index.savedTab
        Layout.fillWidth:true
        ComboBox {
            id:picker
            objectName:"frameTypePicker"
            Layout.fillWidth:true
            model:index.creationActions.map(a=>Object.assign({},a,{choiceName:a.shortLabel||a.label}))
            textRole:"choiceName"
            currentIndex:0
            Accessible.name:qsTr("Frame type to create")
        }
        Button {
            objectName:"addIndexedFrame"
            highlighted:true
            text:index.creationActions[picker.currentIndex]?.buttonLabel||qsTr("Add")
            enabled:picker.currentIndex>=0
            onClicked:{
                const action=index.creationActions[picker.currentIndex]
                if(action)index.startCreation(action.slot,action.id)
            }
        }
    }
    RowLayout{
        visible:index.savedTab
        Layout.fillWidth:true
        TextField{
            id:viewName
            objectName:"newIndexedViewName"
            Layout.fillWidth:true
            placeholderText:qsTr("Name this view")
            maximumLength:96
            onAccepted:saveView.clicked()
        }
        Button{
            id:saveView
            objectName:"addIndexedView"
            text:qsTr("Save view")
            highlighted:true
            enabled:viewName.text.trim().length>0
            onClicked:if(index.services.saveViewportDestination(viewName.text,index.captureArea))viewName.clear()
        }
    }
    Label{
        visible:index.savedTab
        text:qsTr("Saved views are shortcuts. Add a Viewport to show one on the canvas.")
        Layout.fillWidth:true;wrapMode:Text.Wrap;color:index.chrome.secondaryText
        font.pixelSize:12
    }
    TextField{
        id:filter
        objectName:"framesIndexSearch"
        Layout.fillWidth:true
        placeholderText:index.savedTab?qsTr("Find a view"):qsTr("Find by name or type")
        maximumLength:128
    }
    Label{
        visible:list.count===0
        Layout.fillWidth:true
        text:filter.text?qsTr("No matches."):(index.savedTab?qsTr("No saved views yet."):qsTr("No frames on this page yet."))
        wrapMode:Text.Wrap;color:index.chrome.secondaryText
    }
    ListView{
        id:list
        objectName:"framesIndexList"
        Layout.fillWidth:true;Layout.fillHeight:true
        model:index.matching
        clip:true
        spacing:4
        ScrollBar.vertical:ScrollBar{}
        delegate:RowLayout{
            id:entry
            required property var modelData
            width:ListView.view.width
            spacing:0
            ItemDelegate {
                objectName:"indexFrame-"+entry.modelData.id
                Layout.fillWidth:true
                enabled:index.savedTab||entry.modelData.visible
                Accessible.name:index.displayName(entry.modelData)
                contentItem:ColumnLayout{
                    spacing:1
                    Label{
                        Layout.fillWidth:true
                        text:index.displayName(entry.modelData)
                        elide:Text.ElideRight;font.weight:Font.DemiBold
                    }
                    Label{
                        Layout.fillWidth:true
                        text:index.typeName(entry.modelData)+(entry.modelData.nested?qsTr(" · Nested"):"")+
                            (entry.modelData.visible===false?qsTr(" · Hidden"):"")
                        elide:Text.ElideRight;font.pixelSize:11;color:index.chrome.secondaryText
                    }
                }
                onClicked:{
                    const row=entry.modelData
                    if(index.savedTab){
                        if(index.services.followSavedDestination(row.id,index.chrome.viewArea))index.closePanel()
                    }else index.services.revealPlacement(row.context,row.id,index.chrome.viewArea)
                }
            }
            FrameUi.VectorAction {
                objectName:"renameIndexFrame-"+entry.modelData.id
                symbol: "rename"; iconColor: index.chrome.text;Accessible.name:qsTr("Rename %1").arg(index.displayName(entry.modelData))
                enabled:index.savedTab||entry.modelData.editable
                onClicked:index.startRename(entry.modelData)
            }
            FrameUi.VectorAction {
                objectName:"duplicateIndexFrame-"+entry.modelData.id
                symbol: "duplicate"; iconColor: index.chrome.text;Accessible.name:qsTr("Duplicate %1").arg(index.displayName(entry.modelData))
                enabled:index.savedTab||(entry.modelData.editable&&!entry.modelData.attached)
                onClicked:index.duplicate(entry.modelData)
            }
        }
    }
    RowLayout{
        visible:!!index.editRow
        Layout.fillWidth:true
        TextField{
            id:newName
            objectName:"indexedFrameRenameField"
            Accessible.name:qsTr("Frame name")
            Layout.fillWidth:true
            maximumLength:96
            onAccepted:index.saveName()
        }
        Button{objectName:"saveIndexedFrameName";text:qsTr("Save");onClicked:index.saveName()}
        FrameUi.VectorAction {symbol: "close"; iconColor: index.chrome.text;Accessible.name:qsTr("Cancel rename");onClicked:{index.editRow=null;index.editError=""}}
    }
    Label{
        visible:!!index.editError
        text:index.editError;wrapMode:Text.Wrap;Layout.fillWidth:true
        color:index.chrome.text;Accessible.role:Accessible.AlertMessage
    }
}
