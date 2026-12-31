import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ColumnLayout {
    id: root
    required property ColorDraft draft
    property Tones tones: Metrics.tones
    property var modes: ["palette", "wheel", "rgb", "hsl", "hsv"]
    property string mode: modes[0] || "wheel"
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
    // Same touch/pen-friendly gradient track for RGB, HSL and HSV.
    component ChannelTrack: Item {
        id: track
        property real value: 0
        required property var colorAt
        signal sampled(real value)
        implicitHeight: root.touchTarget
        Rectangle {
            id: rail
            anchors.left: parent.left; anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            height: 24; radius: 8; border.color: root.tones.border
            gradient: Gradient {
                orientation: Gradient.Horizontal
                GradientStop { position: 0; color: track.colorAt(0) }
                GradientStop { position: 1/6; color: track.colorAt(1/6) }
                GradientStop { position: 2/6; color: track.colorAt(2/6) }
                GradientStop { position: 3/6; color: track.colorAt(3/6) }
                GradientStop { position: 4/6; color: track.colorAt(4/6) }
                GradientStop { position: 5/6; color: track.colorAt(5/6) }
                GradientStop { position: 1; color: track.colorAt(1) }
            }
        }
        Rectangle {
            width: 18; height: 30; radius: 6
            anchors.verticalCenter: parent.verticalCenter
            x: Math.max(0, Math.min(parent.width-width,track.value*parent.width-width/2))
            color: track.colorAt(track.value); border.color: "white"; border.width: 2
            Rectangle { anchors.fill: parent; anchors.margins: 2; radius: 4; color: "transparent"; border.color: "#333333" }
        }
        MouseArea {
            anchors.fill: parent; preventStealing: true
            function sample(x) { track.sampled(root.draft.clamp(x/width)); root.preview() }
            onPressed:m=>{ root.draft.begin(); sample(m.x) }
            onPositionChanged:m=>{ if(pressed && root.draft.start) sample(m.x) }
            onReleased:if(root.draft.start) root.finish()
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
                text: ({palette:qsTr("Palette"),wheel:qsTr("Wheel"),rgb:"RGB",hsl:"HSL",hsv:"HSV"})[modelData]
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
        model:root.modes.map(key=>({key,label:({palette:qsTr("Palette"),wheel:qsTr("Wheel"),rgb:"RGB",hsl:"HSL",hsv:"HSV"})[key]}))
        textRole:"label";valueRole:"key"
        currentIndex:root.modes.indexOf(root.mode)
        Accessible.name:qsTr("Color editing mode")
        onActivated:index=>root.chooseMode(valueAt(index))
    }
    ComboBox {
        visible: root.mode === "palette" && root.palettes.length > 0
        Layout.fillWidth: true
        implicitHeight: root.touchTarget
        model: root.palettes
        textRole: "label"; valueRole: "key"
        currentIndex: root.palettes.findIndex(p => p.key === root.paletteKey)
        Accessible.name: qsTr("Color palette")
        onActivated: index => root.palettePicked(valueAt(index))
    }
    ColorSwatches {
        visible: root.mode === "palette"
        Layout.fillWidth: true
        Layout.preferredHeight: implicitHeight
        entries: root.swatches
        selected: root.selectedSwatch
        tones: root.tones
        objectNamePrefix: root.swatchPrefix
        targetSize: root.touchTarget
        onPicked: rgb => root.swatchPicked(rgb)
    }
    Canvas {
        id: wheel
        objectName: "colorHueWheel"
        visible: root.mode === "wheel"
        Layout.alignment: Qt.AlignHCenter
        Layout.preferredWidth: Math.min(180, root.width)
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
    ChannelTrack {
        objectName: "colorHsvHue"
        visible: root.mode === "hsv"
        Layout.fillWidth: true
        value: root.draft.hue
        colorAt: v => Qt.hsva(v%1,1,1,1)
        Accessible.name: qsTr("Hue")
        onSampled:v=>root.draft.hue=v===1?359.999/360:v
    }
    Rectangle {
        id: plane
        objectName: "colorShadePlane"
        visible: root.mode === "wheel" || root.mode === "hsv"
        Layout.fillWidth: true; Layout.preferredHeight: 104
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
    // HSL: polar hue and saturation at a reference lightness of 50%.
    // The lightness track is independent (black → selected hue → white).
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
    ChannelTrack {
        objectName: "colorHslLightness"
        visible: root.mode === "hsl"
        Layout.fillWidth: true
        value: root.draft.hslLightness
        colorAt: v => Qt.hsla(root.draft.hue,root.draft.hslSaturation,v,1)
        Accessible.name: qsTr("Lightness")
        onSampled:v=>root.draft.setHsl(root.draft.hue,root.draft.hslSaturation,v)
    }
    GridLayout {
        visible: root.mode === "rgb" || root.mode === "hsl" || root.mode === "hsv"
        Layout.fillWidth:true; columns:2
        Repeater {
            model: 3
            delegate: Label {
                required property int index
                Layout.row:root.mode==="rgb"?index*2:index; Layout.column:0
                text: (root.mode==="rgb"?[qsTr("Red"),qsTr("Green"),qsTr("Blue")]:[qsTr("Hue (°)"),qsTr("Saturation (%)"),root.mode==="hsl"?qsTr("Lightness (%)"):qsTr("Value (%)")])[index]
                color:root.tones.text
            }
        }
        Repeater {
            model:3
            delegate: SpinBox {
                required property int index
                Layout.row:root.mode==="rgb"?index*2:index; Layout.column:1; Layout.fillWidth:true
                objectName:"colorChannel-"+index
                from:0; to:root.mode==="rgb"?255:index===0?359:100
                value:root.mode==="rgb"?root.draft.rgb[index]:root.mode==="hsl"?root.draft.hsl[index]:[Math.round(root.draft.hue*360)%360,Math.round(root.draft.saturation*100),Math.round(root.draft.brightness*100)][index]
                editable:true
                Accessible.name: (root.mode==="rgb"?[qsTr("Red"),qsTr("Green"),qsTr("Blue")]:[qsTr("Hue"),qsTr("Saturation"),root.mode==="hsl"?qsTr("Lightness"):qsTr("Value")])[index]
                onValueModified:root.editChannel(index,value)
            }
        }
        Repeater {
            model:root.mode==="rgb"?3:0
            delegate:ChannelTrack {
                required property int index
                objectName:"colorRgbTrack-"+index
                Layout.row:index*2+1; Layout.column:0; Layout.columnSpan:2
                Layout.fillWidth:true
                value:root.draft.rgb[index]/255
                colorAt:v=>{
                    const rgb=root.draft.rgb.map(n=>n/255)
                    rgb[index]=v
                    return Qt.rgba(rgb[0],rgb[1],rgb[2],1)
                }
                Accessible.name:[qsTr("Red"),qsTr("Green"),qsTr("Blue")][index]
                onSampled:v=>root.updateChannel(index,Math.round(v*255))
            }
        }
    }
    RowLayout {
        visible:root.mode!=="palette"
        Layout.fillWidth:true
        Rectangle { Layout.preferredWidth:root.touchTarget; Layout.preferredHeight:root.touchTarget; radius:6;color:root.draft.color;border.color:root.tones.border }
        TextField {
            id: hexInput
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
    Label {
        visible:root.mode!=="palette"
        Layout.fillWidth:true; color:root.tones.mutedText; wrapMode:Text.WordWrap
        text:qsTr("RGB %1 · %2 · %3   HSL %4° · %5% · %6%").arg(root.draft.rgb[0]).arg(root.draft.rgb[1]).arg(root.draft.rgb[2]).arg(root.draft.hsl[0]).arg(root.draft.hsl[1]).arg(root.draft.hsl[2])
    }
}
