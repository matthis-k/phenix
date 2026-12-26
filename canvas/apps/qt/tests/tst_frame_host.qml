import QtQuick
import QtTest
import ".." as Frames

Item {
    width: 640
    height: 480
    QtObject {
        id: fakeServices
        readonly property var documentToItem: [1,0,0,1,0,0]
    }
    QtObject {
        id: fakeChrome
        property int invocations: 0
    }
    Frames.FramePresenterHost {
        id: host
        anchors.fill: parent
        services: fakeServices
        chrome: fakeChrome
        entries: []
    }
    TestCase {
        name: "GenericFramePresenterHost"
        when: windowShown
        function test_independentContributionsInListOrder() {
            const component=Qt.resolvedUrl("ExampleFrameContributor.qml")
            host.entries=[{plugin:"testB",component},{plugin:"testA",component}]
            tryCompare(host,"actions",[{id:"example",label:"Add example",slot:"testB"},
                                      {id:"example",label:"Add example",slot:"testA"}])
            verify(host.invokeAction("testB","example"))
            compare(fakeChrome.invocations,1)
            verify(!host.invokeAction("unlisted","example"))
            verify(!host.invokeAction("testA","not-found"))
            host.entries=[]
            tryCompare(host,"actions",[])
            verify(!host.interceptsSceneInput(Qt.point(0,0)))
        }
    }
}
