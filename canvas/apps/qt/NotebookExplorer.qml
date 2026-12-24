import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ColumnLayout {
    id: explorer
    required property string currentName
    required property var notebooks
    required property int touchTarget
    property bool canOpen:true
    property bool canShowFolder:Qt.platform.os!=="android"
    property string problem:""
    readonly property string query:search.text.trim().toLocaleLowerCase()
    readonly property var matches:notebooks.filter(book=>!query||book.name.toLocaleLowerCase().includes(query))
    property var contextBook:null
    signal openBook(var book)
    signal returnToPages()
    signal createBook()
    signal browseFiles()
    signal showFolder(var book)
    signal forgetBook(var book)
    spacing:8

    function reset(){
        notebookContext.close()
        search.clear()
        problem=""
    }
    function openContext(book,anchor){
        contextBook=book
        notebookContext.popup(anchor,0,anchor.height)
    }

    RowLayout {
        Layout.fillWidth:true
        Button {
            objectName:"newNotebookSidebarButton"
            text:qsTr("New notebook")
            highlighted:true
            enabled:explorer.canOpen
            Layout.fillWidth:true
            implicitHeight:explorer.touchTarget
            onClicked:explorer.createBook()
        }
        Button {
            objectName:"browseNotebookButton"
            text:qsTr("Browse files…")
            enabled:explorer.canOpen
            Layout.fillWidth:true
            implicitHeight:explorer.touchTarget
            onClicked:explorer.browseFiles()
        }
    }

    RowLayout {
        Layout.fillWidth:true
        TextField {
            id:search
            objectName:"notebookSearchField"
            Layout.fillWidth:true
            Layout.minimumWidth:0
            implicitHeight:explorer.touchTarget
            placeholderText:qsTr("Find a notebook by title")
            Accessible.name:placeholderText
            onTextEdited:explorer.problem=""
            onAccepted:if(explorer.canOpen&&explorer.matches.length===1)explorer.openBook(explorer.matches[0])
        }
        ToolButton {
            objectName:"clearNotebookSearch"
            text:"×"
            Accessible.name:qsTr("Clear notebook search")
            Layout.minimumWidth:explorer.touchTarget
            implicitHeight:explorer.touchTarget
            visible:search.text.length>0
            onClicked:{search.clear();search.forceActiveFocus()}
        }
    }

    ItemDelegate {
        id:current
        objectName:"explorerCurrentNotebook"
        Layout.fillWidth:true
        implicitHeight:explorer.touchTarget
        visible:!explorer.query
        text:explorer.currentName
        Accessible.description:qsTr("Open notebook. Return to its pages.")
        highlighted:true
        contentItem:Label {
            text:qsTr("%1 · Open").arg(current.text)
            elide:Text.ElideRight
            verticalAlignment:Text.AlignVCenter
        }
        onClicked:explorer.returnToPages()
    }

    Label {
        objectName:"notebookExplorerProblem"
        visible:!!explorer.problem
        text:explorer.problem
        wrapMode:Text.WordWrap
        Layout.fillWidth:true
    }
    Label {
        objectName:"emptyNotebookSearch"
        visible:!explorer.matches.length
        text:explorer.query ? qsTr("No matching notebooks.") :
            qsTr("No other notebooks yet. Create one or browse files.")
        wrapMode:Text.WordWrap
        Layout.fillWidth:true
    }
    CanvasListView {
        id:results
        objectName:"notebookExplorerResults"
        Layout.fillWidth:true;Layout.fillHeight:true
        clip:true
        boundsBehavior:Flickable.StopAtBounds
        model:explorer.matches
        delegate:RowLayout {
            id:entry
            required property var modelData
            width:results.width
            spacing:0
            ItemDelegate {
                id:bookRow
                property bool held:false
                objectName:"notebookSearchResult-"+entry.modelData.name
                Accessible.name:entry.modelData.name
                Accessible.description:entry.modelData.location
                Layout.fillWidth:true
                implicitHeight:explorer.touchTarget
                enabled:explorer.canOpen
                text:entry.modelData.name
                contentItem:ColumnLayout {
                    spacing:0
                    Label {
                        text:entry.modelData.name
                        Layout.fillWidth:true
                        elide:Text.ElideRight
                    }
                    Label {
                        text:entry.modelData.location
                        color:palette.mid
                        font.pixelSize:11
                        Layout.fillWidth:true
                        elide:Text.ElideMiddle
                    }
                }
                onPressed:held=false
                onClicked:if(!held)explorer.openBook(entry.modelData)
                onPressAndHold:{
                    held=true
                    explorer.openContext(entry.modelData,bookRow)
                }
                Keys.onMenuPressed:explorer.openContext(entry.modelData,bookRow)
                Keys.onPressed:event=>{
                    if(event.key===Qt.Key_F10&&(event.modifiers&Qt.ShiftModifier)){
                        explorer.openContext(entry.modelData,bookRow)
                        event.accepted=true
                    }
                }
                TapHandler {
                    acceptedButtons:Qt.RightButton
                    onTapped:explorer.openContext(entry.modelData,bookRow)
                }
            }
            ToolButton {
                objectName:"notebookActions-"+entry.modelData.name
                text:"⋯"
                Layout.minimumWidth:explorer.touchTarget
                implicitHeight:explorer.touchTarget
                Accessible.name:qsTr("Actions for %1").arg(entry.modelData.name)
                onClicked:explorer.openContext(entry.modelData,bookRow)
            }
        }
        ScrollBar.vertical:ScrollBar{}
    }

    Menu {
        id:notebookContext
        objectName:"notebookExplorerContext"
        MenuItem {
            objectName:"notebookContextOpen"
            text:qsTr("Open notebook")
            enabled:explorer.canOpen
            onTriggered:if(explorer.contextBook)explorer.openBook(explorer.contextBook)
        }
        MenuItem {
            objectName:"notebookContextFolder"
            text:qsTr("Show containing folder")
            visible:explorer.canShowFolder
            height:visible?implicitHeight:0
            onTriggered:if(explorer.contextBook)explorer.showFolder(explorer.contextBook)
        }
        MenuItem {
            objectName:"notebookContextForget"
            text:qsTr("Remove from Recents")
            visible:explorer.contextBook?.canForget??false
            height:visible?implicitHeight:0
            onTriggered:if(explorer.contextBook)explorer.forgetBook(explorer.contextBook)
        }
    }
}
