pragma ComponentBehavior: Bound
import QtQuick

Item {
    id:semantic
    required property var services
    clip:true
    property var descriptor:({})
    property bool vertical:false
    property bool mirrored:false
    property bool focused:false
    property string tickGroup:""
    property real fraction:0
    // A pressure band has two boundaries; a scalar has only its value.
    property real lowerFraction:NaN
    readonly property bool range:Number.isFinite(lowerFraction)
    readonly property real position:Math.max(0,Math.min(1,fraction))
    Item {
        anchors.centerIn:parent
        width:semantic.vertical?semantic.height:semantic.width
        height:semantic.vertical?semantic.width:semantic.height
        rotation:semantic.vertical?-90:0

        // Normalize to the horizontal axis before swapping orientation.
        // Clipping the fill to the rounded trough keeps the live edge
        // straight, like a volume control, even close to an endpoint.
        Canvas {
            id:pill
            anchors.centerIn:parent
            width:parent.width
            height:Math.max(0,Math.min(26,parent.height-10))
            readonly property color trough:semantic.services.uiIndicatorTrack
            readonly property color fill:semantic.services.uiPrimary
            readonly property color ink:semantic.services.uiOnSurface
            readonly property real current:semantic.mirrored?1-semantic.position:semantic.position
            readonly property real lower:semantic.range
                ? Math.max(0,Math.min(1,semantic.lowerFraction))
                : semantic.descriptor.slider_style==="angle" ? semantic.services.sliderFraction(semantic.descriptor,0) : 0
            readonly property real origin:semantic.mirrored?1-lower:lower
            readonly property bool focused:semantic.focused
            readonly property bool range:semantic.range
            onTroughChanged:requestPaint()
            onFillChanged:requestPaint()
            onInkChanged:requestPaint()
            onCurrentChanged:requestPaint()
            onOriginChanged:requestPaint()
            onFocusedChanged:requestPaint()
            onRangeChanged:requestPaint()
            onWidthChanged:requestPaint()
            onHeightChanged:requestPaint()
            onPaint:{
                const c=getContext("2d")
                c.clearRect(0,0,width,height)
                if (width<=1 || height<=1) return
                const r=Math.min(width,height)/2
                const edge=current*width
                const start=Math.min(origin,current)*width
                const span=Math.abs(current-origin)*width

                c.save()
                c.beginPath()
                c.roundedRect(0,0,width,height,r,r)
                c.clip()
                c.fillStyle=trough.toString()
                c.fillRect(0,0,width,height)

                c.fillStyle=fill.toString()
                c.fillRect(start,0,span,height)

                // Paint the indicator as part of the track rather than
                // as a separate knob. The clip keeps the end caps clean.
                function marker(at) {
                    const x=Math.max(2,Math.min(width-2,at))
                    c.fillStyle=trough.toString()
                    c.fillRect(x-2.5,0,5,height)
                    c.fillStyle=ink.toString()
                    c.fillRect(x-1.5,0,3,height)
                }
                marker(edge)
                if (range && span>0.5) marker(origin*width)
                c.restore()
                if (focused && width>3 && height>3) {
                    c.beginPath()
                    c.roundedRect(1,1,width-2,height-2,Math.max(0,r-1),Math.max(0,r-1))
                    c.strokeStyle=ink.toString()
                    c.lineWidth=1.5
                    c.stroke()
                }
            }
        }
        Repeater {
            model:semantic.services.sliderStops(semantic.descriptor)
            delegate:Rectangle {
                required property real modelData
                required property int index
                objectName:semantic.tickGroup.length ? semantic.tickGroup+"-tick-"+semantic.descriptor.key+"-"+index : ""
                readonly property real position:semantic.services.sliderFraction(semantic.descriptor,modelData)
                x:Math.round((semantic.mirrored?1-position:position)*parent.width)-width/2
                y:parent.height-height
                width:2;height:5;radius:1
                color:Math.abs(position-semantic.position)<0.0001?semantic.services.uiPrimary:semantic.services.uiOnSurfaceVariant
            }
        }
    }
}
