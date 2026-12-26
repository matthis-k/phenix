import QtQuick
import "RadialGeometry.js" as Radial

// A finite, mutually exclusive setting in one wedge. The group owns hit
// testing, pointer capture and state; a supplied delegate is presentation only.
Item {
    id: wedge
    required property real origin
    required property real scaleFactor
    required property var sector
    required property string title
    required property var options // array of { label, accessibleLabel, icon }
    required property int selectedIndex
    required property color accent
    required property color panelColor
    required property color trackColor
    required property color selectionColor
    required property color outlineColor
    required property color ink
    property color accentInk:ink
    required property var fitBox
    property Component optionContent
    signal chosen(int index)

    readonly property real bandInner:sector.inner+(sector.outer-sector.inner)*.44
    readonly property real bandOuter:sector.outer-8
    readonly property real angleInset:Radial.inset(sector.start,sector.end,3)
    readonly property real bandStart:sector.start+angleInset
    readonly property real bandEnd:sector.end-angleInset
    readonly property real step:(bandEnd-bandStart)/Math.max(1,options.length)
    readonly property var segments:options.map((option,i)=>{
        const start=bandStart+i*step,end=start+step
        const hasIcon=option.icon&&optionContent
        const splitLabel=option.label.trim().split(/\s+/)
        const wraps=splitLabel.length===2
        let box=fitBox(start,end,hasIcon?(wraps?22:16):(wraps?12:9),bandInner,bandOuter)
        const hasContent=hasIcon&&box.halfWidth>=9
        if(hasIcon&&!hasContent)box=fitBox(start,end,wraps?12:9,bandInner,bandOuter)
        return {option,index:i,start,end,box,hasContent,wraps,splitLabel}
    })
    property int candidate:-1

    function actionAt(px,py) {
        const x=px/scaleFactor-origin,y=py/scaleFactor-origin
        const radius=Math.hypot(x,y)
        if(!options.length||radius<bandInner||radius>bandOuter)return -1
        const deg=(Math.atan2(y,x)*180/Math.PI+450)%360
        const local=(deg-bandStart+360)%360
        if(local>=bandEnd-bandStart)return -1
        return Math.min(options.length-1,Math.floor(local/step))
    }
    onSegmentsChanged:surface.requestPaint()
    onSelectedIndexChanged:surface.requestPaint()
    onCandidateChanged:surface.requestPaint()
    onAccentChanged:surface.requestPaint()
    onPanelColorChanged:surface.requestPaint()
    onTrackColorChanged:surface.requestPaint()
    onSelectionColorChanged:surface.requestPaint()
    onOutlineColorChanged:surface.requestPaint()
    onInkChanged:surface.requestPaint()
    onAccentInkChanged:surface.requestPaint()

    Canvas {
        id:surface
        anchors.fill:parent
        renderTarget:Canvas.Image
        antialiasing:true
        onWidthChanged:requestPaint()
        onHeightChanged:requestPaint()
        onVisibleChanged:if(visible)requestPaint()
        onPaint:{
            const ctx=getContext("2d");ctx.reset()
            ctx.clearRect(0,0,width,height)
            ctx.scale(wedge.scaleFactor,wedge.scaleFactor)
            const c=wedge.origin
            function arc(a,b,ri,ro,fill,outline){
                Radial.annulus(ctx,c,a,b,ri,ro,fill,outline,1)
            }
            function text(s,box,offset){
                if(box.halfWidth<3)return
                let str=String(s),tail=""
                const max=2*box.halfWidth-2
                while(str.length&&ctx.measureText(str+tail).width>max){str=str.slice(0,-1);tail="…"}
                if(str.length)ctx.fillText(str+tail,box.x,box.y+offset)
            }
            const entry=wedge.sector
            const bodyInset=Radial.inset(entry.start,entry.end,1)
            arc(entry.start+bodyInset,entry.end-bodyInset,entry.inner,entry.outer,wedge.panelColor.toString())
            arc(wedge.bandStart,wedge.bandEnd,wedge.bandInner,wedge.bandOuter,wedge.panelColor.toString(),wedge.outlineColor.toString())
            ctx.fillStyle=wedge.ink.toString();ctx.font="10px sans-serif"
            ctx.textAlign="center";ctx.textBaseline="middle"
            const titleBox=wedge.fitBox(entry.start,entry.end,12,entry.inner,wedge.bandInner)
            const words=wedge.title.split(" ")
            let lines=[wedge.title]
            if(ctx.measureText(wedge.title).width>titleBox.halfWidth*2-2&&words.length>1){
                const split=Math.ceil(words.length/2)
                lines=[words.slice(0,split).join(" "),words.slice(split).join(" ")]
            }
            for(let i=0;i<lines.length;i++)text(lines[i],titleBox,(i-(lines.length-1)/2)*11)

            for(const segment of wedge.segments){
                const active=segment.index===wedge.selectedIndex
                const hot=segment.index===wedge.candidate
                const segmentInset=Radial.inset(segment.start,segment.end,.65)
                arc(segment.start+segmentInset,segment.end-segmentInset,wedge.bandInner+1,wedge.bandOuter-1,
                    (active?wedge.accent:hot?wedge.selectionColor:wedge.trackColor).toString(),
                    hot?(active?wedge.accentInk:wedge.accent).toString():null)
                ctx.fillStyle=(active?wedge.accentInk:wedge.ink).toString()
                ctx.font=active?"bold 10px sans-serif":"10px sans-serif"
                const offset=segment.hasContent?(segment.wraps?6:10):0
                if(segment.wraps&&ctx.measureText(segment.option.label).width>2*segment.box.halfWidth-2){
                    text(segment.splitLabel[0],segment.box,offset-5)
                    text(segment.splitLabel[1],segment.box,offset+5)
                }else text(segment.option.label,segment.box,offset)
            }
        }
    }

    Repeater {
        model:wedge.segments
        delegate:Loader {
            id:slot
            required property var modelData
            active:!!modelData.hasContent&&modelData.box.halfWidth>=9
            sourceComponent:wedge.optionContent
            readonly property var presentation:modelData.option.icon
            readonly property string optionLabel:modelData.option.accessibleLabel||modelData.option.label
            readonly property int indexInWedge:modelData.index
            Accessible.role:Accessible.RadioButton
            Accessible.name:modelData.option.accessibleLabel || (wedge.title+": "+optionLabel)
            Accessible.checkable:true
            Accessible.checked:indexInWedge===wedge.selectedIndex
            Accessible.onPressAction:if(!Accessible.checked)wedge.chosen(indexInWedge)
            width:20*wedge.scaleFactor;height:width
            x:modelData.box.x*wedge.scaleFactor-width/2
            y:(modelData.box.y-(modelData.wraps?12:6))*wedge.scaleFactor-height/2
        }
    }
    MouseArea {
        anchors.fill:parent
        preventStealing:true
        onPressed:mouse=>{
            const index=wedge.actionAt(mouse.x,mouse.y)
            mouse.accepted=index>=0
            wedge.candidate=index
        }
        onPositionChanged:mouse=>{
            if(pressed)wedge.candidate=wedge.actionAt(mouse.x,mouse.y)
        }
        onReleased:mouse=>{
            const index=wedge.actionAt(mouse.x,mouse.y)
            wedge.candidate=-1
            if(index>=0&&index!==wedge.selectedIndex)wedge.chosen(index)
        }
        onCanceled:wedge.candidate=-1
    }
}
