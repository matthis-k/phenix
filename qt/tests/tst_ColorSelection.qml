import QtQuick
import QtTest
import Phenix.Style

Item {
    width: 800; height: 600
    ColorSelector {
        id: selector
        width: 320
        current: "#1e66f5"
        swatches: [["Blue",[30,102,245]],["Red",[230,69,83]]]
        onCommitted: c => current = c
    }
    SignalSpy { id: commits; target: selector; signalName: "committed" }
    SignalSpy { id: previews; target: selector; signalName: "previewed" }
    SignalSpy { id: cancels; target: selector; signalName: "canceled" }
    TestCase {
        name: "ColorSelection"; when: windowShown
        function init() {
            selector.variant="full"
            selector.current="#1e66f5"
            selector.resetMode()
            commits.clear();previews.clear();cancels.clear()
        }
        function test_variantsAndModes() {
            compare(selector.draft.hex,"#1e66f5")
            for (const mode of ["wheel","rgb","hsl","hsv","palette"]) {
                selector.selectMode(mode)
                compare(selector.activeMode,mode)
                compare(selector.draft.hex,"#1e66f5")
            }
            compare(commits.count,0)
            for(const variant of ["quick","compact","palette","full"]){
                selector.variant=variant
                compare(selector.draft.hex,"#1e66f5")
            }
            compare(commits.count,0)
        }
        function test_channelsAndHex() {
            verify(selector.draft.loadHex("#123456"))
            compare(selector.draft.rgb,[18,52,86])
            verify(!selector.draft.loadHex("12345Z"))
            compare(selector.draft.hex,"#123456")
            selector.draft.setRgbChannel(0,255)
            compare(selector.draft.hex,"#ff3456")
            selector.draft.setHsvChannel(0,120)
            selector.draft.setHsvChannel(1,100)
            selector.draft.setHsvChannel(2,100)
            compare(selector.draft.hex,"#00ff00")
            selector.draft.setHslChannel(0,240)
            compare(selector.draft.hex,"#0000ff")
        }
        function test_previewAndCancellation() {
            selector.selectMode("wheel")
            const plane=findChild(findChild(selector,"inlineColorEditor"),"colorShadePlane")
            tryVerify(()=>plane && plane.visible && plane.width>100)
            mousePress(plane,20,20)
            mouseMove(plane,100,60)
            verify(previews.count>0)
            compare(commits.count,0)
            selector.selectMode("hsl")
            compare(selector.draft.hex,"#1e66f5")
            compare(cancels.count,1)
            mouseRelease(selector,100,60)
            compare(commits.count,0)
        }
        function test_releaseOnce() {
            selector.selectMode("wheel")
            const plane=findChild(findChild(selector,"inlineColorEditor"),"colorShadePlane")
            tryVerify(()=>plane && plane.visible && plane.width>100)
            mousePress(plane,20,20)
            mouseMove(plane,100,60)
            compare(commits.count,0)
            mouseRelease(plane,100,60)
            compare(commits.count,1)
        }
        function test_popup() {
            selector.variant="compact"
            const trigger=findChild(selector,"openFullColorSelector")
            const popup=findChild(selector,"fullColorSelectorPopup")
            trigger.clicked()
            tryCompare(popup,"opened",true)
            selector.selectMode("rgb")
            compare(selector.activeMode,"rgb")
            compare(selector.draft.hex,"#1e66f5")
            popup.close()
            tryCompare(popup,"opened",false)
            compare(commits.count,0)
        }
        function test_swatch() {
            selector.choose([230,69,83])
            compare(commits.count,1)
            compare(selector.draft.hex,"#e64553")
            compare(selector.activeMode,"palette")
        }
    }
}
