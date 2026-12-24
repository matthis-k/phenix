import QtQuick
import QtTest
import ".." as CanvasUi

Item {
    width:400;height:200
    property string sliderStyle:""
    QtObject {
        id:theme
        property color uiIndicatorTrack:"#203048"
        property color uiOnSurface:"#ffffff"
        property color uiOnSurfaceVariant:"#99a8cb"
        property color uiPrimary:"#76b3ff"
        function sliderStops(d) { return d.marks || [] }
        function sliderFraction(d,value) { return (value-(d.min||0))/((d.max||100)-(d.min||0)) }
    }
    Rectangle {
        id:panel
        anchors.fill:parent
        color:"#111820"
        CanvasUi.CanvasStylusSlider {
            id:slider
            x:10;y:10;width:180;height:48
            from:0;to:100;value:50
            handle:Item { width:0;height:0 }
            background:CanvasUi.CanvasSemanticTrack {
                objectName:"track"
                x:10;y:6;width:160;height:36
                services:theme
                descriptor:({key:"strength",marks:[0,50,100],slider_style:sliderStyle})
                tickGroup:"test"
                fraction:slider.position
            }
        }
        CanvasUi.CanvasSemanticTrack {
            id:vertical
            x:228;y:10;width:30;height:120
            services:theme
            fraction:.5
        }
        CanvasUi.CanvasSemanticTrack {
            id:rtl
            x:10;y:68;width:160;height:36
            services:theme
            mirrored:true
            fraction:.5
        }
        CanvasUi.CanvasSemanticTrack {
            id:signed
            x:10;y:120;width:160;height:36
            services:theme
            descriptor:({slider_style:"angle",min:-180,max:180})
            fraction:.25
        }
        CanvasUi.CanvasSemanticTrack {
            x:218;y:148;width:160;height:36
            services:theme
            fraction:.75
            lowerFraction:.25
        }
    }

    TestCase {
        name:"SemanticTrack";when:windowShown
        function init() { sliderStyle=""; slider.value=50 }
        function colorAt(x,y,wanted) {
            tryVerify(()=>Qt.colorEqual(grabImage(panel).pixel(x,y),wanted))
        }
        function test_filled_thick_track_and_edge_marker() {
            colorAt(60,25,theme.uiPrimary)
            colorAt(128,25,theme.uiIndicatorTrack)
            // The marker spans the track and is visibly thicker than a tick.
            for(const y of [21,33,45]) {
                colorAt(100,y,theme.uiOnSurface)
                const rendered=grabImage(panel)
                verify(rendered.pixel(99,y).r>0.5)
                verify(rendered.pixel(101,y).r>0.5)
            }
            colorAt(20,25,panel.color) // rounded cap
            verify(findChild(slider.background,"test-tick-strength-1"))
        }
        function test_width_and_opacity_share_the_plain_track() {
            for(const style of ["width","opacity"]) {
                sliderStyle=style
                for(const y of [23,33,43])colorAt(60,y,theme.uiPrimary)
                colorAt(125,33,theme.uiIndicatorTrack)
                colorAt(100,33,theme.uiOnSurface)
            }
        }
        function test_vertical_mirrored_and_signed_origin() {
            vertical.vertical=true
            colorAt(243,100,theme.uiPrimary)
            colorAt(243,40,theme.uiIndicatorTrack)
            colorAt(120,80,theme.uiPrimary)
            colorAt(50,80,theme.uiIndicatorTrack)
            colorAt(73,132,theme.uiPrimary)
            colorAt(38,132,theme.uiIndicatorTrack)
            colorAt(114,132,theme.uiIndicatorTrack)
        }
        function test_minimum_and_maximum_preserve_visible_track() {
            slider.value=0
            colorAt(60,25,theme.uiIndicatorTrack)
            colorAt(150,25,theme.uiIndicatorTrack)
            slider.value=100
            colorAt(60,25,theme.uiPrimary)
            colorAt(150,25,theme.uiPrimary)
        }
        function test_range_has_fill_between_endpoints_only() {
            colorAt(239,166,theme.uiIndicatorTrack)
            colorAt(297,166,theme.uiPrimary)
            colorAt(355,166,theme.uiIndicatorTrack)
            for(const y of [154,166,177]) {
                colorAt(258,y,theme.uiOnSurface)
                colorAt(338,y,theme.uiOnSurface)
            }
        }
        function test_click_unfilled_track_moves_value_and_fill() {
            mouseClick(slider,124,14)
            verify(slider.value>60)
            colorAt(114,25,theme.uiPrimary)
        }
    }
}
