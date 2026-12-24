import QtQuick
import QtTest
import ".." as Diagram
import "../../../frame-ui/qt" as Frames

Item {
    width: 720; height: 480
    readonly property string original: "flowchart LR\nA[Start] --> B[End]\n"
    readonly property string edited: "flowchart LR\nA[Unapplied] --> B[End]\n"
    function row(context, id, x, source) {
        return {context,id,transform:[1,0,0,1,x,40],editable:true,
                payload:{rect:[0,0,310,250],source}}
    }

    QtObject {
        id: service
        property string key: "1/1"
        property var rows: []
        signal extensionSceneChanged()
        function extensionContextKey() { return key }
        function frameRows(type) { return rows }
        function show(context, entries) {
            key = context
            rows = entries
            extensionSceneChanged()
        }
    }
    QtObject {
        id: appearance
        property color surface: "white"
        property color text: "black"
    }
    Diagram.DiagramPastePresenter { id: diagram; services: service; chrome: appearance }
    Frames.FramePlacementLayer {
        id: host
        anchors.fill: parent
        providers: diagram.providers
        documentToItem: [1,0,0,1,0,0]
    }

    TestCase {
        name: "MermaidDraftLifecycle"
        when: windowShown
        function views() {
            const out = []
            function visit(item) {
                if (item.objectName === "mermaidFrame") out.push(item)
                for (const child of item.children) visit(child)
            }
            visit(host)
            return out
        }
        function get(id) { return views().find(v => v.frame.id === id) }
        function write(id, text) {
            const frame = get(id)
            const tab = findChild(frame,"mermaidFrameSourceTab")
            mouseClick(tab)
            const editor = findChild(frame,"mermaidFrameSource")
            editor.forceActiveFocus()
            editor.text = text
            tryCompare(frame,"dirty",true)
        }
        function test_pan_zoom_page_changes_and_conflicts() {
            service.show("1/1",[row("1/1","a",30,original),row("1/1","b",365,original)])
            tryVerify(() => views().length === 2)
            write("a",edited)

            host.documentToItem = [1,0,0,1,-1000,0]
            tryVerify(() => views().length === 0)
            host.documentToItem = [1,0,0,1,0,0]
            tryVerify(() => views().length === 2)
            compare(get("a").draft,edited)
            verify(get("a").sourceMode)
            compare(get("b").draft,original)

            host.documentToItem = [0.2,0,0,0.2,0,0]
            tryVerify(() => views().length === 0)
            service.show("1/2",[row("1/2","a",30,original)])
            host.documentToItem = [1,0,0,1,0,0]
            tryVerify(() => get("a")?.frame.context === "1/2")
            compare(get("a").draft,original)
            const other = "flowchart LR\nA[Changed elsewhere] --> B[End]\n"
            service.show("1/1",[row("1/1","a",30,other)])
            tryVerify(() => get("a")?.frame.context === "1/1")
            compare(get("a").draft,edited)
            verify(get("a").conflicted)
            verify(!findChild(get("a"),"mermaidFrameApply").enabled)
            get("a").resetDraft()
            compare(get("a").draft,other)
            verify(!get("a").dirty)
            verify(!get("a").conflicted)

            write("a",edited)
            service.show("1/1",[])
            tryVerify(() => views().length === 0)
            service.show("1/1",[row("1/1","a",30,original)])
            tryVerify(() => !!get("a"))
            compare(get("a").draft,original)
            write("a",edited)

            service.show("2/1",[row("2/1","a",30,original)])
            tryVerify(() => get("a")?.frame.context === "2/1")
            compare(get("a").draft,original)
        }
    }
}
