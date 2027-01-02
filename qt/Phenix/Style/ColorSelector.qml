import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "PopupPlacement.js" as PopupPlacement

// The host supplies colors/palettes and owns transactions. Layout variants
// change presentation only; they all operate on one draft.
ColumnLayout {
    id: root
    property string variant: "full" // compact, quick, palette, full
    property color current: "#000000"
    property bool markCurrent: true
    property var swatches: []
    property var palettes: []
    property string paletteKey: ""
    property var modes: ["palette", "wheel", "rgb", "hsl", "hsv"]
    property string swatchPrefix: "colorSwatch-"
    property Tones tones: Metrics.tones
    property real touchTarget: 48
    readonly property alias draft: model
    signal previewed(color color)
    signal committed(color color)
    signal canceled()
    signal palettePicked(string key)
    spacing: 4
    ColorDraft {id:model}
    function reload() { model.finish();model.load(current) }
    function cancel() {if(model.cancel())canceled();reload()}
    function choose(rgb) {
        if(!model.loadRgb(rgb))return
        model.finish()
        committed(model.color)
    }
    readonly property string activeMode: fullPopup.opened?editor.mode:inlineEditor.mode
    function selectMode(next) {if(fullPopup.opened)editor.chooseMode(next);else inlineEditor.chooseMode(next)}
    function resetMode() {if(model.start)cancel();inlineEditor.mode=variant==="full"?modes[0]:"palette";reload()}
    onCurrentChanged: if (!model.start) model.load(current)
    onVariantChanged: resetMode()
    Component.onCompleted: resetMode()
    Button {
        visible:root.variant==="compact"||root.variant==="quick"
        Layout.fillWidth:root.variant==="quick"
        implicitHeight:root.touchTarget
        text:root.variant==="compact"?qsTr("Color"):qsTr("Custom color…")
        objectName:"openFullColorSelector"
        contentItem:RowLayout {
            Rectangle { Layout.preferredWidth:28;Layout.preferredHeight:28;radius:6;color:model.color;border.color:root.tones.border }
            Label {text:parent.parent.text;Layout.fillWidth:true;color:root.tones.text}
        }
        onClicked:fullPopup.open()
    }
    ColorEditorPanel {
        id:inlineEditor
        objectName:"inlineColorEditor"
        visible:root.variant!=="compact"
        Layout.fillWidth:true
        draft:model;tones:root.tones
        modes:root.variant==="full"?root.modes:["palette"]
        swatches:root.swatches;selectedSwatch:root.markCurrent?[Math.round(root.current.r*255),Math.round(root.current.g*255),Math.round(root.current.b*255)]:null
        palettes:root.palettes;paletteKey:root.paletteKey
        swatchPrefix:root.swatchPrefix;touchTarget:root.touchTarget
        onPalettePicked:key=>root.palettePicked(key)
        onSwatchPicked:rgb=>root.choose(rgb)
        onPreviewed:c=>root.previewed(c)
        onAccepted:c=>root.committed(c)
        onCanceled:root.canceled()
    }
    Popup {
        id:fullPopup
        objectName:"fullColorSelectorPopup"
        parent:Overlay.overlay
        padding:8
        modal:false;focus:true
        closePolicy:Popup.CloseOnEscape|Popup.CloseOnPressOutside
        width:Math.min(336,parent.width-16)
        height:Math.min(parent.height-16,editor.implicitHeight+16)
        background:Surface {tones:root.tones;border.color:root.tones.border;border.width:1}
        property rect anchorBounds:Qt.rect(0,0,0,0)
        readonly property var placement:PopupPlacement.place(anchorBounds,{width,height},
            {x:0,y:0,width:parent.width,height:parent.height},4,["below","above","right","left"],8)
        x:placement?.x ?? Math.max(8,Math.min(parent.width-width-8,anchorBounds.x))
        y:placement?.y ?? Math.max(8,Math.min(parent.height-height-8,anchorBounds.y+anchorBounds.height))
        onAboutToShow:{
            root.reload()
            const at=root.mapToItem(parent,0,0)
            anchorBounds=Qt.rect(at.x,at.y,root.width,root.touchTarget)
            editor.mode=root.modes.includes("wheel")?"wheel":root.modes[0]
        }
        onAboutToHide:root.cancel()
        contentItem:ScrollView {
            clip:true
            contentWidth:availableWidth
            ColorEditorPanel {
                id:editor
                objectName:"popupColorEditor"
                width:parent.width
                draft:model;tones:root.tones;modes:root.modes
                swatches:root.swatches;selectedSwatch:inlineEditor.selectedSwatch
                palettes:root.palettes;paletteKey:root.paletteKey;touchTarget:root.touchTarget
                swatchPrefix:root.swatchPrefix
                onPalettePicked:key=>root.palettePicked(key)
                onSwatchPicked:rgb=>root.choose(rgb)
                onPreviewed:c=>root.previewed(c)
                onAccepted:c=>root.committed(c)
                onCanceled:root.canceled()
            }
        }
    }
}
