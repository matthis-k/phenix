import QtQuick
import QtTest
import ".." as CanvasUi

Item {
    width:360
    height:560
    CanvasUi.NotebookExplorer {
        id:explorer
        anchors.fill:parent
        touchTarget:48
        currentName:"Open document"
        notebooks:[
            {name:"Sketchbook",location:"In Canvas",path:"managed"},
            {name:"External notes",location:"/tmp",path:"external",canForget:true}
        ]
    }
    SignalSpy{id:opened;target:explorer;signalName:"openBook"}
    SignalSpy{id:returned;target:explorer;signalName:"returnToPages"}
    SignalSpy{id:forgotten;target:explorer;signalName:"forgetBook"}
    SignalSpy{id:browsed;target:explorer;signalName:"browseFiles"}

    TestCase {
        name:"NotebookExplorer"
        when:windowShown
        function init(){
            explorer.reset()
            opened.clear()
            returned.clear()
            forgotten.clear()
            browsed.clear()
            // Resetting search restores the current card and changes the
            // list geometry on the next layout polish.
            waitForPolish(explorer)
        }
        function test_tapCurrentAndOther(){
            mouseClick(findChild(explorer,"explorerCurrentNotebook"))
            compare(returned.count,1)
            const item=findChild(explorer,"notebookSearchResult-Sketchbook")
            mouseClick(item)
            compare(opened.count,1)
            compare(opened.signalArguments[0][0].path,"managed")
        }
        function test_holdDoesNotOpenAndForgetUsesExactRow(){
            const item=findChild(explorer,"notebookSearchResult-External notes")
            mousePress(item)
            const menu=findChild(explorer,"notebookExplorerContext")
            tryCompare(menu,"opened",true,2000)
            mouseRelease(item)
            compare(opened.count,0)
            mouseClick(findChild(explorer,"notebookContextForget"))
            compare(forgotten.count,1)
            compare(forgotten.signalArguments[0][0].path,"external")
        }
        function test_searchNoMatchesKeepsBrowse(){
            const search=findChild(explorer,"notebookSearchField")
            search.text="  absent  "
            compare(explorer.matches.length,0)
            verify(findChild(explorer,"emptyNotebookSearch").visible)
            verify(!findChild(explorer,"explorerCurrentNotebook").visible)
            mouseClick(findChild(explorer,"browseNotebookButton"))
            compare(browsed.count,1)
            search.text="  SkETch "
            compare(explorer.matches.map(book=>book.path),["managed"])
            search.forceActiveFocus()
            keyClick(Qt.Key_Return)
            compare(opened.count,1)
            compare(opened.signalArguments[0][0].path,"managed")
        }
    }
}
