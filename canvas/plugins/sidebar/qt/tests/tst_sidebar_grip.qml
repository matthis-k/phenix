import QtQuick
import QtTest
import ".." as Shell
import Phenix.Canvas

Item {
    id: view
    width: 640
    height: 480

    QtObject {
        id: api
        property int dockX: 0
        property int sidebarCapacity: 480
        property bool sidebarResizing: false
        property bool canvasTouched: false
        function canvasHasContact() { return canvasTouched }
        property bool sidebarUtility: false
        property real sidebarExtent: 0
        property real previewStop: 0
        readonly property real sidebarSnapWidth:previewStop
        property real floor: 0
        readonly property var sidebarLayouts: SidebarLayout.compose([
            [{mode:"family",minimum:68}],
            [{mode:"quick",minimum:52},{mode:"full",minimum:320}]
        ])
        readonly property Item contentItem: view
        readonly property color uiSurface: "white"
        readonly property color uiFocus: "blue"
        readonly property var glyphs: ({chevronLeft:"M 16 6 L 10 12 L 16 18",chevronRight:"M 8 6 L 14 12 L 8 18"})
        function dockInward(x) { return dockX ? -x : x }
        function beginResize(minimum) { floor=minimum; previewStop=sidebarExtent; sidebarResizing=true }
        function previewResize(width) {
            previewStop=SidebarLayout.latched(sidebarLayouts,width,previewStop,floor,sidebarCapacity)
        }
        function cancelResize() { sidebarResizing=false }
        function resizeSidebar(width) { sidebarExtent=width }
        function finishSidebarResize(width,dragged) {
            if(dragged) previewResize(width)
            sidebarExtent=dragged ? previewStop : width
            sidebarResizing=false
        }
    }

    Shell.CanvasSidebarGrip {
        id: grip
        adaptive: api
        x: 200
        width: 20
        height: view.height
    }

    TestCase {
        name: "SidebarGrip"
        when: windowShown
        function init() {
            api.sidebarResizing=false
            api.sidebarExtent=0
            api.sidebarCapacity=480
            api.sidebarUtility=false
            api.dockX=0
            api.canvasTouched=false
        }
        function test_tapStepsAndReturnsToQuick() {
            for(const side of [0,1]){
                api.dockX=side
                api.sidebarExtent=0
                for(const width of [68,120,388,120]){
                    mouseClick(grip,10,240)
                    compare(api.sidebarExtent,width)
                    verify(!api.sidebarResizing)
                }
            }
        }
        function test_touchAndKeyboardRespectCapacity() {
            api.sidebarCapacity=140
            api.sidebarExtent=68
            touchEvent(grip).press(0,grip,10,240).commit()
            touchEvent(grip).release(0,grip,10,240).commit()
            tryCompare(api,"sidebarExtent",120)
            grip.forceActiveFocus()
            keyClick(Qt.Key_Space)
            compare(api.sidebarExtent,68)
            api.dockX=1
            keyClick(Qt.Key_Left)
            compare(api.sidebarExtent,120)
            keyClick(Qt.Key_Left)
            compare(api.sidebarExtent,120)
            api.sidebarExtent=0
            api.sidebarCapacity=40
            compare(grip.tapTarget,null)
        }
        function test_onlyFingersReachPastTheStrip() {
            for(const side of [0,1]){
                const beside=side?-25:45
                api.dockX=side
                api.sidebarExtent=68
                const tap=(x,y)=>{
                    touchEvent(grip).press(0,grip,x,y).commit()
                    touchEvent(grip).release(0,grip,x,y).commit()
                    return api.sidebarExtent
                }
                mouseClick(view,grip.x+beside,240)
                compare(api.sidebarExtent,68,"the mouse keeps the narrow strip")
                compare(tap(side?45:-25,240),68,"nothing extra over the sidebar")
                compare(tap(beside,340),68,"only next to the pill")
                api.canvasTouched=true
                compare(tap(beside,240),68,"a hand on the page keeps the page")
                api.canvasTouched=false
                compare(tap(beside,240),120,"a finger may land beside the pill")
                const sign=side?-1:1
                touchEvent(grip).press(0,grip,beside,240).commit()
                touchEvent(grip).move(0,grip,beside+sign*150,240).commit()
                touchEvent(grip).move(0,grip,beside+sign*268,240).commit()
                touchEvent(grip).release(0,grip,beside+sign*268,240).commit()
                compare(api.sidebarExtent,388,"and drag from there")
            }
        }
        function test_dragBackAndCancelAreNotTaps() {
            mousePress(grip,10,240)
            mouseMove(grip,110,240)
            mouseMove(grip,10,240)
            mouseRelease(grip,10,240)
            compare(api.sidebarExtent,0)
            mousePress(grip,10,240)
            keyClick(Qt.Key_Escape)
            mouseRelease(grip,10,240)
            compare(api.sidebarExtent,0)
            verify(!api.sidebarResizing)
        }
        function test_gripFlickLimits_data() {
            return [
                {tag:"left dock quick flick right", side:0, edge:false, delta:30, expected:120},
                {tag:"right dock quick flick left", side:1, edge:false, delta:30, expected:120},
                {tag:"one unit short", side:0, edge:false, delta:267, expected:120},
                {tag:"reaches full", side:0, edge:false, delta:268, expected:388},
                {tag:"beyond capacity", side:0, edge:false, delta:310, capacity:387, expected:120},
                {tag:"shrinking reaches rail", side:0, edge:false, delta:-85, expected:0},
                {tag:"outer fast drag does not promote", side:0, edge:true, delta:30, expected:120}
            ]
        }
        function test_gripFlickLimits(row) {
            api.sidebarExtent=120
            api.sidebarCapacity=row.capacity ?? 480
            api.dockX=row.side
            const sign=row.side ? -1 : 1
            const end=10+row.delta*sign
            mousePress(grip,10,240)
            mouseMove(grip,end,240,0,Qt.LeftButton)
            const preview=api.previewStop
            mouseRelease(grip,end,240,Qt.LeftButton,Qt.NoModifier,0)
            compare(preview,row.expected,"live preview")
            compare(api.sidebarExtent,row.expected,"settled layout")
        }
        function test_touchFlickDoesNotSkip() {
            for(const side of [0,1]){
                const sign=side===0?1:-1
                api.dockX=side
                api.sidebarExtent=120
                touchEvent(grip).press(0,grip,10,240).commit()
                touchEvent(grip).move(0,grip,10+sign*15,240).commit()
                touchEvent(grip).move(0,grip,10+sign*30,240).commit()
                verify(grip.tracking)
                touchEvent(grip).release(0,grip,10+sign*30,240).commit()
                tryCompare(api,"sidebarResizing",false)
                compare(api.sidebarExtent,120)
            }
        }
        function test_pressJitterDoesNotPreviewAnotherLayout() {
            if(Qt.styleHints.startDragDistance<=1) skip("Platform drag threshold is too small")
            api.sidebarExtent=120
            mousePress(grip,10,240)
            mouseMove(grip,9,240,0,Qt.LeftButton)
            const moved=grip.moved
            const preview=api.previewStop
            keyClick(Qt.Key_Escape)
            mouseRelease(grip,9,240,Qt.LeftButton,Qt.NoModifier,0)
            verify(!moved)
            compare(preview,120)
            compare(api.sidebarExtent,120)
        }
        function test_twoWayLatch_data(){
            return [{tag:"left",side:0},{tag:"right",side:1}]
        }
        function test_twoWayLatch(row){
            api.sidebarExtent=120
            api.dockX=row.side
            const origin=10, sign=row.side?-1:1
            const advance=width=>mouseMove(grip,origin+sign*(width-120),240,0,Qt.LeftButton)
            mousePress(grip,origin,240)
            for(const [w,stop] of [[387,120],[388,388],[386,388],[377,388],[376,120],[382,120],[388,388]]){
                advance(w);compare(api.previewStop,stop)
            }
            advance(386)
            mouseRelease(grip,origin+sign*(386-120),240)
            compare(api.sidebarExtent,388)
        }
        function test_reversalAndCancel() {
            api.sidebarExtent=120
            mousePress(grip,10,240)
            mouseMove(grip,300,240,0,Qt.LeftButton)
            compare(api.previewStop,388)
            mouseMove(grip,40,240,0,Qt.LeftButton)
            compare(api.previewStop,120)
            mouseRelease(grip,40,240,Qt.LeftButton,Qt.NoModifier,0)
            compare(api.sidebarExtent,120)
            mousePress(grip,10,240)
            mouseMove(grip,300,240,0,Qt.LeftButton)
            keyClick(Qt.Key_Escape)
            mouseRelease(grip,300,240,Qt.LeftButton,Qt.NoModifier,0)
            compare(api.sidebarExtent,120)
            verify(!api.sidebarResizing)
        }
        function test_utilityTapDoesNotResize() {
            api.sidebarExtent=68
            api.sidebarUtility=true
            mouseClick(grip,10,240)
            compare(api.sidebarExtent,68)
        }
        function test_cueOnlyShowsMovableDirections_data(){
            return [{tag:"left dock",side:0},{tag:"right dock",side:1}]
        }
        function test_cueOnlyShowsMovableDirections(row) {
            api.dockX=row.side
            const grow=row.side?"left":"right", shrink=row.side?"right":"left"
            compare(grip.cue,grow)
            api.sidebarExtent=120
            compare(grip.cue,"both")
            api.sidebarCapacity=387
            compare(grip.cue,shrink)
            api.sidebarCapacity=480
            api.sidebarExtent=388
            compare(grip.cue,shrink)
            const sign=row.side?-1:1
            mousePress(grip,10,240)
            mouseMove(grip,10-sign*25,240,0,Qt.LeftButton)
            compare(api.previewStop,120)
            compare(grip.cue,"both")
            mouseRelease(grip,10-sign*25,240)
            compare(grip.cue,"both")
            api.sidebarExtent=0
            api.sidebarCapacity=10
            compare(grip.cue,"none")
            verify(!grip.enabled)
        }
    }
}
