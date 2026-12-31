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
    function editChannel(index, value) {
        if (mode === "rgb") draft.setRgbChannel(index, value)
        else if(mode === "hsl") draft.setHslChannel(index, value)
        else draft.setHsvChannel(index,value)
        finish()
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
    Rectangle {
        id: plane
        objectName: "colorShadePlane"
        visible: root.mode === "wheel"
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
    GridLayout {
        visible: root.mode === "rgb" || root.mode === "hsl" || root.mode === "hsv"
        Layout.fillWidth:true; columns:2
        Repeater {
            model: 3
            delegate: Label {
                required property int index
                Layout.row:index; Layout.column:0
                text: (root.mode==="rgb"?[qsTr("Red"),qsTr("Green"),qsTr("Blue")]:[qsTr("Hue (°)"),qsTr("Saturation (%)"),root.mode==="hsl"?qsTr("Lightness (%)"):qsTr("Value (%)")])[index]
                color:root.tones.text
            }
        }
        Repeater {
            model:3
            delegate: SpinBox {
                required property int index
                Layout.row:index; Layout.column:1; Layout.fillWidth:true
                objectName:"colorChannel-"+index
                from:0; to:root.mode==="rgb"?255:index===0?359:100
                value:root.mode==="rgb"?root.draft.rgb[index]:root.mode==="hsl"?root.draft.hsl[index]:[Math.round(root.draft.hue*360)%360,Math.round(root.draft.saturation*100),Math.round(root.draft.brightness*100)][index]
                editable:true
                Accessible.name: (root.mode==="rgb"?[qsTr("Red"),qsTr("Green"),qsTr("Blue")]:[qsTr("Hue"),qsTr("Saturation"),root.mode==="hsl"?qsTr("Lightness"):qsTr("Value")])[index]
                onValueModified:root.editChannel(index,value)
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
