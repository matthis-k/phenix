import QtQuick
import QtTest
import ".." as Frames

Item {
    width: 640
    height: 480
    function row(id,rect,order,context) {
        return {id, context, rect, order, transform:[1,0,0,1,0,0]}
    }
    function source(rows) {
        return [{id:"example.preview", rows, component:Qt.resolvedUrl("ExampleFrame.qml")}]
    }
    Frames.FramePlacementLayer {
        id: host
        anchors.fill: parent
        providers: []
        documentToItem: [1,0,0,1,0,0]
    }
    TestCase {
        name: "GenericFramePlacement"
        when: windowShown
        function init() {
            host.providers = []
            host.documentToItem = [1,0,0,1,0,0]
        }
        function test_denseMixedProvidersKeepOnlyVisiblePresenters() {
            // Eight independent providers, with overlapping IDs across providers.
            // Each column is one page-width apart; three are visible at a time.
            const make = offset => Array.from({length:8},(_,provider) => ({
                id:"stress-"+provider,
                component:Qt.resolvedUrl("ExampleFrame.qml"),
                rows:Array.from({length:12},(_,i) =>
                    row("f"+i,[30+205*i+offset,18+55*provider,140,100],provider,"provider"+provider))
            }))
            const visibleCount = () => {
                let count = 0
                for (let p = 0; p < 8; p++)
                    for (let i = 0; i < 12; i++)
                        if (findChild(host,"example-provider"+p+"-f"+i)) count++
                return count
            }
            host.providers = make(0)
            tryVerify(() => visibleCount() === 24)
            const item = findChild(host,"example-provider4-f1")
            item.localCounter = 73
            host.providers = make(8).reverse()
            tryVerify(() => visibleCount() === 24)
            compare(findChild(host,"example-provider4-f1"),item)
            compare(item.localCounter,73)
            for (let step=1;step<=8;++step) {
                host.documentToItem = [1,0,0,1,-205*step,0]
                tryVerify(() => visibleCount() === 24)
                verify(host.interceptsSceneInput(Qt.point(65,35)))
                verify(!host.interceptsSceneInput(Qt.point(185,35)))
            }
            host.documentToItem = [1,0,0,1,-8000,0]
            tryVerify(() => visibleCount() === 0)
            verify(!host.interceptsSceneInput(Qt.point(65,35)))
            // At thumbnail zoom, placements remain but controls do not intercept.
            host.documentToItem = [0.2,0,0,0.2,0,0]
            tryVerify(() => visibleCount() === 0)
            verify(!host.interceptsSceneInput(Qt.point(65,35)))
            host.documentToItem = [1,0,0,1,0,0]
            tryVerify(() => visibleCount() === 24)
            compare(findChild(host,"example-provider4-f1").localCounter,0)
        }
        function test_providerWithoutMediaOrCanvasService() {
            const a = row("a",[80,90,160,130],0,"pageA")
            host.providers = source([a])
            tryVerify(() => !!findChild(host,"example-pageA-a"))
            const instance = findChild(host,"example-pageA-a")
            instance.localCounter = 7
            verify(host.interceptsSceneInput(Qt.point(130,150)))
            verify(!host.interceptsSceneInput(Qt.point(20,35)))

            // Mutating geometry and appending a sibling must preserve live
            // plugin-local state (page, player, text selection, etc.).
            const larger = row("a",[140,100,170,160],3,"pageA")
            const b = row("b",[350,150,160,130],2,"pageA")
            host.providers = source([b,larger])
            tryVerify(() => !!findChild(host,"example-pageA-b"))
            compare(findChild(host,"example-pageA-a"),instance)
            compare(instance.localCounter,7)
            compare(instance.width,170)
            compare(instance.parent.parent.x,140)
            compare(instance.parent.parent.z,3)
            host.providers = source([larger])
            tryVerify(() => !findChild(host,"example-pageA-b"))
            compare(findChild(host,"example-pageA-a"),instance)

            // Same object ID on a different notebook page is a new lease.
            host.providers = source([row("a",[140,100,170,160],0,"pageB")])
            tryVerify(() => !!findChild(host,"example-pageB-a"))
            compare(findChild(host,"example-pageB-a").localCounter,0)
            verify(!findChild(host,"example-pageA-a"))
            host.documentToItem = [1,0,0,1,800,0]
            tryVerify(() => !findChild(host,"example-pageB-a"))
            verify(!host.interceptsSceneInput(Qt.point(180,150)))
        }
    }
}
