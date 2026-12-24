import QtQuick
import QtQuick.Controls
import "RadialGeometry.js" as Radial
import "ThemePalette.js" as Colors

Item {
    id: picker
    required property real scaleFactor
    required property real origin
    required property color accent
    required property color panelColor
    required property color innerColor
    required property color selectionColor
    required property color outlineColor
    required property color ink
    property color rimColor:outlineColor
    onRimColorChanged:chrome.requestPaint()
    onPanelColorChanged:chrome.requestPaint()
    onInnerColorChanged:chrome.requestPaint()
    onSelectionColorChanged:chrome.requestPaint()
    onInkChanged:chrome.requestPaint()
    signal back()
    signal apply(var rgb)
    property color initial: "#000000"
    property real hue: 0
    property real saturation: 0
    property real brightness: 0
    readonly property color draft: Qt.hsva(hue, saturation, brightness, 1)
    readonly property var channels: [draft.r,draft.g,draft.b].map(n=>Math.round(n*255))
    readonly property string hex: "#" + channels.map(n=>n.toString(16).padStart(2,"0")).join("").toUpperCase()
    readonly property real radius:185
    readonly property real hueInner:153
    readonly property real actionInner:192
    readonly property real actionOuter:246
    readonly property real hueCenter:(radius+hueInner)/2
    readonly property var actions:[
        {key:"apply",start:140,end:166,label:qsTr("Apply")},
        {key:"hex",start:166,end:194,label:qsTr("Hex")},
        {key:"back",start:194,end:220,label:qsTr("Back")}
    ]
    property string inputOwner:""
    property var dragStart:null

    function load(rgb) {
        const [r,g,b]=Array.from(rgb).map(n=>n/255)
        const hi=Math.max(r,g,b), lo=Math.min(r,g,b), delta=hi-lo
        hue=delta===0?0:(hi===r?(g-b)/delta+6:hi===g?(b-r)/delta+2:(r-g)/delta+4)%6/6
        saturation=hi===0?0:delta/hi
        brightness=hi
    }
    function begin(rgb) {
        const values=rgb&&rgb.length===3?rgb:[0,0,0]
        initial=Qt.rgba(values[0]/255,values[1]/255,values[2]/255,1)
        load(values)
        inputOwner=""
        dragStart=null
        hexField.visible=false
        forceActiveFocus()
    }
    function useHex() {
        if(!hexField.visible)return true
        const value=hexField.text.trim().replace(/^#/,"")
        if(!/^[a-fA-F0-9]{6}$/.test(value))return false
        load([0,2,4].map(i=>parseInt(value.slice(i,i+2),16)))
        hexField.visible=false
        Qt.inputMethod.hide()
        forceActiveFocus()
        return true
    }
    function activate(action) {
        if(action==="back"){
            hexField.visible=false
            Qt.inputMethod.hide()
            back()
        }else if(action==="apply"){
            if(useHex())apply(channels)
        }else if(action==="hex"){
            hexField.text=hex
            hexField.visible=true
            hexField.forceActiveFocus()
            hexField.selectAll()
        }
    }
    function polar(px,py) {
        const x=px/scaleFactor-origin,y=py/scaleFactor-origin
        return {x,y,r:Math.hypot(x,y),angle:(Math.atan2(y,x)*180/Math.PI+450)%360}
    }
    function target(pos) {
        if(pos.r>=hueInner&&pos.r<=radius)return "hue"
        if(Math.abs(pos.x)<=90&&pos.y>=-104&&pos.y<=53)return "shade"
        if(pos.r>=actionInner&&pos.r<=actionOuter){
            const entry=actions.find(a=>pos.angle>=a.start&&pos.angle<a.end)
            return entry?entry.key:""
        }
        return ""
    }
    function adjust(pos) {
        if(inputOwner==="hue")hue=pos.angle/360
        else if(inputOwner==="shade"){
            saturation=Math.max(0,Math.min(1,(pos.x+90)/180))
            brightness=1-Math.max(0,Math.min(1,(pos.y+104)/157))
        }
    }
    function cancelDrag() {
        if(dragStart){
            hue=dragStart.hue
            saturation=dragStart.saturation
            brightness=dragStart.brightness
        }
        dragStart=null
        inputOwner=""
    }
    Keys.onEscapePressed:event=>{activate("back");event.accepted=true}

    Canvas {
        id: chrome
        anchors.fill:parent
        renderTarget:Canvas.Image
        antialiasing:true
        onWidthChanged:requestPaint()
        onHeightChanged:requestPaint()
        onVisibleChanged:if(visible)requestPaint()
        onPaint:{
            const ctx=getContext("2d");ctx.reset()
            ctx.clearRect(0,0,width,height)
            ctx.scale(picker.scaleFactor,picker.scaleFactor)
            const c=picker.origin,rad=a=>(a-90)*Math.PI/180
            function arc(a,b,ri,ro,fill){
                ctx.beginPath();ctx.arc(c,c,ro,rad(a),rad(b),false)
                ctx.arc(c,c,ri,rad(b),rad(a),true)
                ctx.closePath();ctx.fillStyle=fill;ctx.fill()
            }
            const shadow=Qt.rgba(0,0,0,Colors.luminance(picker.panelColor.toString())>.45?.34:.60)
            const clear=Qt.rgba(0,0,0,0)
            Radial.backplate(ctx,c,0,360,0,picker.radius,picker.innerColor,picker.rimColor,shadow,clear)
            const actions=picker.actions
            Radial.backplate(ctx,c,actions[0].start,actions[actions.length-1].end,
                             picker.actionInner-2,picker.actionOuter,picker.innerColor,picker.rimColor,shadow,clear)
            ctx.beginPath();ctx.arc(c,c,picker.radius,0,2*Math.PI)
            ctx.fillStyle=picker.panelColor.toString();ctx.fill()
            ctx.beginPath();ctx.arc(c,c,picker.hueInner-1,0,2*Math.PI)
            ctx.fillStyle=picker.innerColor.toString();ctx.fill()
            for(let i=0;i<180;i++)
                arc(i*2,(i+1)*2+.18,picker.hueInner+3,picker.radius-4,Qt.hsva(i/180,.82,.94,1).toString())
            ctx.textAlign="center";ctx.textBaseline="middle"
            for(const a of picker.actions){
                arc(a.start+.75,a.end-.75,picker.actionInner,picker.actionOuter,a.key==="apply"?picker.selectionColor.toString():picker.panelColor.toString())
                const t=rad((a.start+a.end)/2),r=(picker.actionInner+picker.actionOuter)/2
                ctx.fillStyle=picker.ink.toString();ctx.font="12px sans-serif"
                ctx.fillText(a.label,c+Math.cos(t)*r,c+Math.sin(t)*r-(a.key==="hex"?7:0))
            }
        }
    }
    Label {
        text:qsTr("Custom color")
        color:picker.ink;font.pixelSize:15*picker.scaleFactor
        anchors.horizontalCenter:parent.horizontalCenter
        y:(picker.origin-133)*picker.scaleFactor
    }
    Rectangle {
        objectName:"radialPickerShade"
        x:(picker.origin-90)*picker.scaleFactor;y:(picker.origin-104)*picker.scaleFactor
        width:180*picker.scaleFactor;height:157*picker.scaleFactor
        radius:5
        gradient:Gradient{orientation:Gradient.Horizontal;GradientStop{position:0;color:"white"} GradientStop{position:1;color:Qt.hsva(picker.hue,1,1,1)}}
        Rectangle{anchors.fill:parent;radius:parent.radius;gradient:Gradient{GradientStop{position:0;color:"transparent"} GradientStop{position:1;color:"black"}}}
        Rectangle{
            x:picker.saturation*parent.width-width/2;y:(1-picker.brightness)*parent.height-height/2
            width:15*picker.scaleFactor;height:width;radius:width/2;color:picker.draft;border.color:"white";border.width:2
        }
    }
    Rectangle {
        x:(picker.origin+Math.sin(picker.hue*2*Math.PI)*picker.hueCenter)*picker.scaleFactor-width/2
        y:(picker.origin-Math.cos(picker.hue*2*Math.PI)*picker.hueCenter)*picker.scaleFactor-height/2
        width:19*picker.scaleFactor;height:width;radius:width/2;color:Qt.hsva(picker.hue,.82,.94,1)
        border.color:"white";border.width:2
    }
    Row {
        anchors.horizontalCenter:parent.horizontalCenter
        y:(picker.origin+69)*picker.scaleFactor;spacing:12*picker.scaleFactor
        Repeater {
            model:[{label:qsTr("Current"),color:picker.initial},{label:qsTr("Draft"),color:picker.draft}]
            delegate:Column {
                required property var modelData
                spacing:3*picker.scaleFactor
                Label{text:modelData.label;color:picker.ink;font.pixelSize:10*picker.scaleFactor;anchors.horizontalCenter:parent.horizontalCenter}
                Rectangle{color:modelData.color;width:53*picker.scaleFactor;height:17*picker.scaleFactor;radius:4;border.color:picker.outlineColor}
            }
        }
    }
    Label {
        visible:!hexField.visible
        text:picker.hex;color:picker.ink;font.pixelSize:10*picker.scaleFactor
        anchors.horizontalCenter:parent.horizontalCenter
        y:(picker.origin+220)*picker.scaleFactor
    }
    MouseArea {
        anchors.fill:parent;preventStealing:true
        onPressed:mouse=>{
            const pos=picker.polar(mouse.x,mouse.y)
            picker.inputOwner=picker.target(pos)
            if(picker.inputOwner==="hue"||picker.inputOwner==="shade"){
                if(!picker.useHex())picker.inputOwner=""
                else picker.dragStart={hue:picker.hue,saturation:picker.saturation,brightness:picker.brightness}
            }
            picker.adjust(pos)
        }
        onPositionChanged:mouse=>{if(pressed)picker.adjust(picker.polar(mouse.x,mouse.y))}
        onReleased:mouse=>{
            const pos=picker.polar(mouse.x,mouse.y), owner=picker.inputOwner
            picker.adjust(pos)
            picker.inputOwner=""
            picker.dragStart=null
            if(owner!=="hue"&&owner!=="shade"&&owner===picker.target(pos))picker.activate(owner)
        }
        onCanceled:picker.cancelDrag()
    }
    TextField {
        id:hexField
        objectName:"radialPickerHex"
        visible:false
        selectByMouse:true
        width:104*picker.scaleFactor;height:37*picker.scaleFactor
        x:(picker.origin-52)*picker.scaleFactor;y:(picker.origin+207)*picker.scaleFactor
        font.pixelSize:13*picker.scaleFactor
        horizontalAlignment:Text.AlignHCenter
        color:/^#?[a-fA-F0-9]{6}$/.test(text)?picker.ink:(picker.innerColor.hslLightness<0.5?"#ffb4a9":"#a32020")
        inputMethodHints:Qt.ImhNoPredictiveText
        Accessible.name:qsTr("Hex color")
        background:Rectangle{color:picker.innerColor;radius:6;border.color:picker.accent}
        onAccepted:picker.useHex()
    }
}
