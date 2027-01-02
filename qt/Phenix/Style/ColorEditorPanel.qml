import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ColumnLayout {
    id: root
    required property ColorDraft draft
    property Tones tones: Metrics.tones
    // Ways to mix a color. None leaves the palette alone.
    property var modes: ["wheel", "rgb", "hsl", "hsv"]
    property string mode: modes[0] || ""
    property var swatches: []
    property var selectedSwatch: null
    property var palettes: [] // {key, label}
    property string paletteKey: ""
    property string swatchPrefix: "colorSwatch-"
    property real touchTarget: 48
    signal palettePicked(string key)
    signal swatchPicked(var rgb)
    signal previewed(color color)
    signal accepted(color color)
    signal canceled()
    spacing: 4
    function preview() { previewed(draft.color) }
    function finish() { draft.finish(); accepted(draft.color) }
    function cancel() { if (draft.cancel()) canceled() }
    function chooseMode(next) {
        if (!modes.includes(next) || mode === next) return
        cancel()
        mode = next
    }
    function updateChannel(index, value) {
        if (mode === "rgb") draft.setRgbChannel(index, value)
        else if(mode === "hsl") draft.setHslChannel(index, value)
        else draft.setHsvChannel(index,value)
    }
    function editChannel(index, value) { updateChannel(index, value); finish() }
    function channelMaximum(index) { return mode==="rgb"?255:index===0?359:100 }
    function channelValue(index) {
        return mode==="rgb"?draft.rgb[index]:mode==="hsl"?draft.hsl[index]:
            [Math.round(draft.hue*360)%360,Math.round(draft.saturation*100),Math.round(draft.brightness*100)][index]
    }
    function channelName(index) {
        return (mode==="rgb"?[qsTr("Red"),qsTr("Green"),qsTr("Blue")]:
            [qsTr("Hue"),qsTr("Saturation"),mode==="hsl"?qsTr("Lightness"):qsTr("Value")])[index]
    }
    function channelColor(index, v) {
        if(mode==="rgb"){
            const rgb=draft.rgb.map(n=>n/255)
            rgb[index]=v
            return Qt.rgba(rgb[0],rgb[1],rgb[2],1)
        }
        if(index===0) return Qt.hsva(v%1,1,1,1)
        if(mode==="hsl") return Qt.hsla(draft.hue,index===1?v:draft.hslSaturation,index===2?v:draft.hslLightness,1)
        return Qt.hsva(draft.hue,index===1?v:draft.saturation,index===2?v:draft.brightness,1)
    }
    // Use the shared shell slider. The small pointer adapter keeps document
    // preview, release and gesture cancellation semantics with no new artwork.
    component ChannelTrack: ValueSlider {
        id: track
        required property var colorAt
        signal sampled(real value)
        from:0; to:359; stepSize:1
        tones:root.tones
        hitHeight:root.touchTarget
        trackColorAt:colorAt
        interactionPressed:gesture.pressed
        onMoved: { sampled(position); root.finish() }
        MouseArea {
            id:gesture
            anchors.fill:parent; preventStealing:true
            function sample(x,y) {
                track.sampled(root.draft.clamp(track.horizontal?x/width:1-y/height))
                root.preview()
            }
            onPressed:m=>{
                track.forceActiveFocus(Qt.MouseFocusReason)
                root.draft.begin(); sample(m.x,m.y)
            }
            onPositionChanged:m=>{if(pressed && root.draft.start)sample(m.x,m.y)}
            onReleased:if(root.draft.start)root.finish()
            onCanceled:root.cancel()
        }
    }
    ControlGroup {
        visible: root.modes.length > 1 && root.width >= root.modes.length*60
        Layout.fillWidth: true
        joinMode: "joined"
        outerRadius: 12
        Repeater {
            model: root.modes
            delegate: Button {
                id: tab
                required property string modelData
                Layout.fillWidth: true; Layout.preferredWidth: 1; Layout.minimumWidth: 48
                leftPadding:4;rightPadding:4
                implicitHeight: root.touchTarget
                objectName: "colorMode-" + modelData
                readonly property bool selected: root.mode === modelData
                text: ({wheel:qsTr("Wheel"),rgb:"RGB",hsl:"HSL",hsv:"HSV"})[modelData]
                Accessible.checkable: true
                Accessible.checked: selected
                background: Surface {
                    tones: root.tones
                    color: tab.selected || tab.down ? root.tones.control : root.tones.window
                    border.color: tab.selected || tab.activeFocus ? root.tones.accent : root.tones.border
                    border.width: tab.selected ? 2 : 1
                }
                onClicked: root.chooseMode(modelData)
                TapHandler {
                    acceptedDevices: PointerDevice.Stylus | PointerDevice.Airbrush
                    acceptedPointerTypes: PointerDevice.Pen | PointerDevice.Eraser
                    onTapped: tab.clicked()
                }
            }
        }
    }
    ComboBox {
        visible:root.modes.length>1&&root.width<root.modes.length*60
        Layout.fillWidth:true;implicitHeight:root.touchTarget
        model:root.modes.map(key=>({key,label:({wheel:qsTr("Wheel"),rgb:"RGB",hsl:"HSL",hsv:"HSV"})[key]}))
        textRole:"label";valueRole:"key"
        currentIndex:root.modes.indexOf(root.mode)
        Accessible.name:qsTr("Color editing mode")
        onActivated:index=>root.chooseMode(valueAt(index))
    }
    ChannelTrack {
        objectName: "colorHsvHue"
        visible: root.mode === "hsv"
        Layout.fillWidth: true
        Layout.maximumWidth: Infinity
        value: Math.round(root.draft.hue*360)%360
        colorAt: v => Qt.hsva(v%1,1,1,1)
        Accessible.name: qsTr("Hue")
        onSampled:v=>root.draft.setHsvChannel(0,Math.round(v*359))
    }
    // Beside each other where they fit, so that the palette needs no scrolling.
    GridLayout {
        id: shades
        visible: root.mode === "wheel" || root.mode === "hsv"
        Layout.fillWidth: true
        columns: root.width >= 290 ? 2 : 1
        columnSpacing: 8; rowSpacing: 4
        Canvas {
            id: wheel
            objectName: "colorHueWheel"
            visible: root.mode === "wheel"
            Layout.alignment: Qt.AlignHCenter
            Layout.preferredWidth: Math.min(168, root.width)
            Layout.preferredHeight: width
            property real hue: root.draft.hue
            onHueChanged: requestPaint()
            onWidthChanged: requestPaint()
            onHeightChanged: requestPaint()
            onVisibleChanged: if (visible) requestPaint()
            onPaint: {
                const c=getContext("2d"), r=width*.39
                c.clearRect(0,0,width,height)
                c.lineWidth=width*.16
                for(let i=0;i<180;i++){
                    c.strokeStyle=Qt.hsva(i/180,1,1,1).toString()
                    c.beginPath();c.arc(width/2,height/2,r,i*Math.PI/90,(i+1.15)*Math.PI/90);c.stroke()
                }
                const a=hue*Math.PI*2
                c.beginPath();c.arc(width/2+r*Math.cos(a),height/2+r*Math.sin(a),6,0,2*Math.PI)
                c.lineWidth=2;c.strokeStyle="white";c.stroke()
                c.lineWidth=1;c.strokeStyle="black";c.stroke()
            }
            Rectangle {
                anchors.centerIn: parent
                width: parent.width*.53; height: width; radius: width/2
                color: root.draft.color; border.color: root.tones.border
            }
            MouseArea {
                anchors.fill: parent; preventStealing: true
                function sample(x,y) {
                    const dx=x-width/2,dy=y-height/2
                    if (Math.abs(dx)+Math.abs(dy)<2) return
                    root.draft.hue=(Math.atan2(dy,dx)/(2*Math.PI)+1)%1
                    root.preview()
                }
                onPressed: m => {
                    const r=Math.hypot(m.x-width/2,m.y-height/2)
                    if(r<width*.28||r>width*.49){m.accepted=false;return}
                    root.draft.begin();sample(m.x,m.y)
                }
                onPositionChanged: m => {if(pressed && root.draft.start)sample(m.x,m.y)}
                onReleased: if(root.draft.start)root.finish()
                onCanceled: root.cancel()
            }
        }
        Rectangle {
            id: plane
            objectName: "colorShadePlane"
            visible: root.mode === "wheel" || root.mode === "hsv"
            Layout.fillWidth: true; Layout.preferredHeight: root.mode === "wheel" && shades.columns > 1 ? 156 : 104
            radius: 6; clip: true
            gradient: Gradient { orientation: Gradient.Horizontal; GradientStop { position:0; color:"white" } GradientStop { position:1; color:Qt.hsva(root.draft.hue,1,1,1) } }
            Rectangle { anchors.fill: parent; gradient: Gradient { GradientStop { position:0;color:"transparent" } GradientStop { position:1;color:"black" } } }
            Rectangle {
                width: 14; height: width; radius: width/2; color:"transparent"; border.color:"white"; border.width:2
                x: Math.max(0, Math.min(parent.width-width,root.draft.saturation*parent.width-width/2))
                y: Math.max(0, Math.min(parent.height-height,(1-root.draft.brightness)*parent.height-height/2))
            }
            MouseArea {
                anchors.fill:parent; preventStealing:true
                function sample(x,y){
                    root.draft.saturation=root.draft.clamp(x/width)
                    root.draft.brightness=1-root.draft.clamp(y/height)
                    root.preview()
                }
                onPressed:m=>{root.draft.begin();sample(m.x,m.y)}
                onPositionChanged:m=>{if(pressed && root.draft.start)sample(m.x,m.y)}
                onReleased:if(root.draft.start)root.finish()
                onCanceled:root.cancel()
            }
        }
    }
    // HSL: polar hue and saturation at a reference lightness of 50%.
    // Lightness is independent and edited in the shared vertical channel row.
    Canvas {
        id: hslDisk
        objectName: "colorHslDisk"
        visible: root.mode === "hsl"
        Layout.alignment: Qt.AlignHCenter
        Layout.preferredWidth: Math.min(164,root.width)
        Layout.preferredHeight: width
        property real hue: root.draft.hue
        property real saturation: root.draft.hslSaturation
        onWidthChanged: requestPaint()
        onHeightChanged: requestPaint()
        onVisibleChanged: if(visible) requestPaint()
        onPaint: {
            const c=getContext("2d"), x=width/2, y=height/2, r=Math.min(x,y)-5
            c.clearRect(0,0,width,height)
            // Continuous hue field, with a radial saturation overlay.
            const hueGradient=c.createConicalGradient(x,y,0)
            for(let i=0;i<=6;i++)
                hueGradient.addColorStop(i/6,Qt.hsla((1-i/6)%1,1,.5,1).toString())
            c.fillStyle=hueGradient; c.beginPath(); c.arc(x,y,r,0,Math.PI*2); c.fill()
            const g=c.createRadialGradient(x,y,0,x,y,r)
            g.addColorStop(0,"#808080"); g.addColorStop(1,"rgba(128,128,128,0)")
            c.fillStyle=g; c.beginPath(); c.arc(x,y,r,0,Math.PI*2); c.fill()
        }
        Rectangle {
            width: 16; height: width; radius: width/2
            x: hslDisk.width/2+(hslDisk.width/2-5)*hslDisk.saturation*Math.cos(hslDisk.hue*2*Math.PI)-width/2
            y: hslDisk.height/2+(hslDisk.height/2-5)*hslDisk.saturation*Math.sin(hslDisk.hue*2*Math.PI)-height/2
            color: root.draft.color; border.color: "white"; border.width: 2
            Rectangle { anchors.fill: parent; anchors.margins:2; radius:width/2; color:"transparent"; border.color:"#333333" }
        }
        MouseArea {
            anchors.fill: parent; preventStealing: true
            function sample(x,y) {
                const dx=x-width/2, dy=y-height/2
                const r=Math.hypot(dx,dy)
                const hue=r<1?root.draft.hue:(Math.atan2(dy,dx)/(2*Math.PI)+1)%1
                root.draft.setHsl(hue,root.draft.clamp(r/(Math.min(width,height)/2-5)),root.draft.hslLightness)
                root.preview()
            }
            onPressed:m=>{
                if(Math.hypot(m.x-width/2,m.y-height/2)>Math.min(width,height)/2){m.accepted=false;return}
                root.draft.begin(); sample(m.x,m.y)
            }
            onPositionChanged:m=>{if(pressed && root.draft.start)sample(m.x,m.y)}
            onReleased:if(root.draft.start)root.finish()
            onCanceled:root.cancel()
        }
    }
    RowLayout {
        visible: root.mode === "rgb" || root.mode === "hsl" || root.mode === "hsv"
        Layout.fillWidth:true
        spacing: 8
        Repeater {
            model:root.mode==="rgb"||root.mode==="hsl"||root.mode==="hsv"?3:0
            delegate:ColumnLayout {
                id:channel
                required property int index
                Layout.fillWidth:true
                Layout.preferredWidth:1
                spacing:4
                Label {
                    Layout.fillWidth:true
                    horizontalAlignment:Text.AlignHCenter
                    text:root.channelName(channel.index)
                    color:root.tones.text
                    elide:Text.ElideRight
                }
                ChannelTrack {
                    objectName:root.mode==="rgb"?"colorRgbTrack-"+channel.index:
                        root.mode==="hsl"&&channel.index===2?"colorHslLightness":"colorChannelTrack-"+channel.index
                    Layout.alignment:Qt.AlignHCenter
                    Layout.preferredHeight:120
                    Layout.preferredWidth:root.touchTarget+12
                    orientation:Qt.Vertical
                    to:root.channelMaximum(channel.index)
                    value:root.channelValue(channel.index)
                    colorAt:v=>root.channelColor(channel.index,v)
                    Accessible.name:root.channelName(channel.index)
                    onSampled:v=>root.updateChannel(channel.index,Math.round(v*root.channelMaximum(channel.index)))
                }
                PlainTextField {
                    id:entry
                    theme: ControlTheme { target:entry; tones:root.tones }
                    objectName:"colorChannel-"+channel.index
                    Layout.fillWidth:true
                    Layout.preferredWidth:1
                    implicitHeight:root.touchTarget
                    horizontalAlignment:Text.AlignHCenter
                    text:String(root.channelValue(channel.index))
                    inputMethodHints:Qt.ImhDigitsOnly
                    selectByMouse:true
                    validator:IntValidator {bottom:0;top:root.channelMaximum(channel.index)}
                    Accessible.name:root.channelName(channel.index)
                    Accessible.description:root.mode==="rgb"?"0–255":channel.index===0?qsTr("Degrees, 0–359"):qsTr("Percent, 0–100")
                    onActiveFocusChanged:if(!activeFocus && !acceptableInput)
                        text=Qt.binding(()=>String(root.channelValue(channel.index)))
                    onEditingFinished:{
                        if(acceptableInput && Number(text)!==root.channelValue(channel.index))
                            root.editChannel(channel.index,Number(text))
                        text=Qt.binding(()=>String(root.channelValue(channel.index)))
                    }
                }
            }
        }
    }
    RowLayout {
        visible:root.mode!==""
        Layout.fillWidth:true
        Rectangle { Layout.preferredWidth:root.touchTarget; Layout.preferredHeight:root.touchTarget; radius:6;color:root.draft.color;border.color:root.tones.border }
        PlainTextField {
            id: hexInput
            theme: ControlTheme { target:hexInput; tones:root.tones }
            objectName:"colorHex"
            Layout.fillWidth:true; implicitHeight:root.touchTarget
            text:root.draft.hex
            Accessible.name:qsTr("Hex color")
            validator:RegularExpressionValidator {regularExpression:/#?[0-9a-fA-F]{6}/}
            onAccepted:if(root.draft.loadHex(text))root.finish()
            Connections {
                target:root.draft
                function onHexChanged(){hexInput.text=root.draft.hex}
            }
        }
    }
    // The palette stays in reach below every way to mix a color.
    ComboBox {
        visible: root.palettes.length > 0
        Layout.fillWidth: true
        implicitHeight: root.touchTarget
        model: root.palettes
        textRole: "label"; valueRole: "key"
        currentIndex: root.palettes.findIndex(p => p.key === root.paletteKey)
        Accessible.name: qsTr("Color palette")
        onActivated: index => root.palettePicked(valueAt(index))
    }
    ColorSwatches {
        visible: root.swatches.length > 0
        Layout.fillWidth: true
        Layout.preferredHeight: implicitHeight
        entries: root.swatches
        selected: root.selectedSwatch
        tones: root.tones
        objectNamePrefix: root.swatchPrefix
        targetSize: root.touchTarget
        onPicked: rgb => root.swatchPicked(rgb)
    }
}
