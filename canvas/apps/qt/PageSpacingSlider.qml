import QtQuick
import QtQuick.Controls

// Pattern spacing in millimetres, with a light pull towards common rulings.
// Dragging previews; letting go commits once.
CanvasStylusSlider {
    id:slider
    required property var services
    required property var paperStyle
    property bool editable:true
    property string tickGroup:"page"
    signal previewed(var style)
    signal committed(var style)

    readonly property real unitsPerMillimetre:96/25.4
    readonly property var descriptor:({key:"page-spacing",logarithmic:true,snap_marks:true,
        kind:{type:"number",min:3,max:40},marks:[5,7,10,15,20].map(mm=>[mm,String(mm)])})
    readonly property real stored:(paperStyle.pattern===1?paperStyle.y:paperStyle.x)/unitsPerMillimetre
    // A number only while a finger, pen or mouse holds the slider.
    property real draft:NaN
    readonly property real shown:Number.isFinite(draft)?draft:stored
    readonly property var shownStyle:styleFor(shown)
    readonly property string shownText:qsTr("%1 mm").arg(Number(shown.toFixed(1)).toLocaleString(Qt.locale(),"f",shown%1<.05||shown%1>.95?0:1))
    function styleFor(mm) {
        // Scale both axes, so that an uneven grid keeps its shape.
        const factor=stored>0?mm/stored:1
        return Object.assign({},paperStyle,{x:paperStyle.x*factor,y:paperStyle.y*factor})
    }
    function preview(fraction) {
        const mm=services.sliderValue(descriptor,fraction)
        if(!editable||mm===draft)return
        draft=mm
        previewed(styleFor(mm))
    }
    function commit() {
        if(!Number.isFinite(draft))return
        const style=styleFor(draft)
        draft=NaN
        committed(style)
    }
    enabled:editable
    padding:0;penInset:10
    focusPolicy:Qt.TabFocus
    from:0;to:1
    Accessible.name:qsTr("Pattern spacing")
    Accessible.description:shownText
    Binding on value {
        value:slider.services.sliderFraction(slider.descriptor,slider.stored)
        when:!slider.pressed&&!Number.isFinite(slider.draft)
        restoreMode:Binding.RestoreNone
    }
    onMoved:{
        preview(value)
        if(!pressed)commit()
    }
    onPressedChanged:if(!pressed)commit()
    onPenMoved:fraction=>preview(fraction)
    onPenFinished:commit()
    background:CanvasSemanticTrack {
        services:slider.services
        descriptor:slider.descriptor
        x:slider.verticalPen?(slider.width-width)/2:10
        y:slider.verticalPen?10:(slider.height-height)/2
        width:slider.verticalPen?30:slider.width-20
        height:slider.verticalPen?slider.height-20:30
        vertical:slider.verticalPen;mirrored:slider.mirrored
        focused:slider.visualFocus;tickGroup:slider.tickGroup
        fraction:slider.services.sliderFraction(slider.descriptor,slider.shown)
    }
    handle:Item {
        x:slider.verticalPen?(slider.width-width)/2:6+slider.visualPosition*(slider.width-12-width)
        y:slider.verticalPen?6+slider.visualPosition*(slider.height-12-height):(slider.height-height)/2
        width:slider.verticalPen?38:8;height:slider.verticalPen?8:38
    }
}
