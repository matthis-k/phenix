import QtQuick
import QtTest
import ".." as FrameUi

Rectangle {
    id: scene
    width: 96
    height: 96
    color: "#20242b"
    FrameUi.VectorAction {
        id: action
        objectName: "tested-action"
        width: 48
        height: 48
        anchors.centerIn: parent
        iconColor: "#f4e3ba"
        symbol: "close"
    }
    TestCase {
        name: "FrameVectorActions"
        when: windowShown
        function test_symbols_data() {
            return ["close","rename","duplicate","left","right","more","search","up","down","external","play","pause","unregistered"]
                .map(symbol=>({tag:symbol,symbol:symbol}))
        }
        function test_symbols(row) {
            action.symbol=row.symbol
            const glyph=findChild(action,"glyph-tested-action")
            verify(glyph&&glyph.visible&&action.glyphPath.length>0)
            tryVerify(()=>{
                const image=grabImage(scene)
                for(let y=0;y<image.height;y++)
                    for(let x=0;x<image.width;x++){
                        const ink=image.pixel(x,y)
                        if(ink.r>0.6&&ink.g>0.55&&ink.b>0.4)return true
                    }
                return false
            })
        }
    }
}
