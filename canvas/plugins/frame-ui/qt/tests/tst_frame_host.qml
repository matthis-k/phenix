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
        registrations: ({})
    }
    TestCase {
        name: "GenericFramePresenterHost"
        when: windowShown
        function test_independentContributionsFromProfile() {
            const component=Qt.resolvedUrl("ExampleFrameContributor.qml")
            host.registrations=({"frames.testA":{component},"frames.testB":{component},"sidebar":{component}})
            tryCompare(host,"actions",[{id:"example",label:"Add example",slot:"frames.testA"},
                                      {id:"example",label:"Add example",slot:"frames.testB"}])
            verify(host.invokeAction("frames.testB","example"))
            compare(fakeChrome.invocations,1)
            verify(!host.invokeAction("sidebar","example"))
            verify(!host.invokeAction("frames.testA","not-found"))
            host.registrations=({})
            tryCompare(host,"actions",[])
            verify(!host.interceptsSceneInput(Qt.point(0,0)))
        }
    }
}
