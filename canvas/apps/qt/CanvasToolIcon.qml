import QtQuick
import QtQuick.Shapes

Shape {
    required property var theme
    id: glyphShape
    property string svg: ""
    property color ink: theme.uiOnSurface
    property string colorSample: ""
    property string sampleColorHex: ""
    readonly property bool colorSampleVisible:colorSample.length>0&&sampleColorHex.length>0
    property color sampleBackdrop:theme.uiSurface
    readonly property color sampleInk:colorSampleVisible?sampleColorHex:"transparent"
    function luminance(c) {
        function linear(v){return v<=0.04045?v/12.92:Math.pow((v+0.055)/1.055,2.4)}
        return 0.2126*linear(c.r)+0.7152*linear(c.g)+0.0722*linear(c.b)
    }
    readonly property real sampleLuminance:luminance(sampleInk)
    readonly property real backdropLuminance:luminance(sampleBackdrop)
    readonly property bool sampleOutline:colorSampleVisible&&
        (Math.max(sampleLuminance,backdropLuminance)+0.05)/(Math.min(sampleLuminance,backdropLuminance)+0.05)<2.2
    implicitWidth: 24; implicitHeight: 24
    width:24; height:24
    // CurveRenderer provides analytic antialiasing on the GPU, with
    // the native QPainter fallback on the software scenegraph.
    // No low-DPI texture or full-window multisampling is needed.
    preferredRendererType:Shape.CurveRenderer
    antialiasing:true
    // A 24-unit optical grid for every glyph, not only colored
    // brushes. Keep square geometry centered in non-square slots.
    readonly property real glyphExtent:Math.min(width,height)
    transform:[
        Scale{xScale:glyphShape.glyphExtent/24;yScale:xScale},
        Translate{x:(glyphShape.width-glyphShape.glyphExtent)/2;y:(glyphShape.height-glyphShape.glyphExtent)/2}
    ]
    ShapePath {
        // Keep the fill equal to the selected color; add only a fine
        // neutral keyline when it would disappear into the backdrop.
        strokeWidth:glyphShape.sampleOutline?0.8:0
        strokeColor:glyphShape.sampleOutline?(glyphShape.backdropLuminance>0.18?"#526173":"#f2f4f7"):"transparent"
        joinStyle:ShapePath.RoundJoin
        fillColor:glyphShape.sampleInk
        PathSvg{path:glyphShape.colorSample}
    }
    ShapePath {
        strokeColor:glyphShape.ink
        strokeWidth:2
        fillColor:"transparent"
        capStyle:ShapePath.RoundCap
        joinStyle:ShapePath.RoundJoin
        PathSvg{path:glyphShape.svg}
    }
}
