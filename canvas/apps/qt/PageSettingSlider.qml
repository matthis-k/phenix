import QtQuick
import QtQuick.Controls

// A number that a page pattern offers. Dragging previews; letting go commits
// once.
CanvasStylusSlider {
    id:slider
    required property var services
    required property var source
    // The pattern's description of this number.
    required property var setting
    property bool editable:true
    property string tickGroup:"page"

    readonly property real stored:Number(source.state.values?.[setting.key]??setting.default)
    // A number only while a finger, pen or mouse holds the slider.
    property real draft:NaN
    readonly property real shown:Number.isFinite(draft)?draft:stored
    readonly property string shownText:source.text(setting,shown)
    function preview(fraction) {
        const value=services.sliderValue(setting,fraction)
        if(!editable||value===draft)return
        draft=value
        source.preview({[setting.key]:value})
    }
    function commit() {
        if(!Number.isFinite(draft))return
        const value=draft
        draft=NaN
        // A closed menu, another pattern or another page has dropped the draft.
        if(source.drafting)source.store({[setting.key]:value})
    }
    Component.onDestruction:if(Number.isFinite(draft))source.clear()
    enabled:editable
    padding:0;penInset:10
    focusPolicy:Qt.TabFocus
    from:0;to:1
    Accessible.name:source.title(setting)
    Accessible.description:shownText
    Binding on value {
        value:slider.services.sliderFraction(slider.setting,slider.stored)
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
        descriptor:slider.setting
        x:slider.verticalPen?(slider.width-width)/2:10
        y:slider.verticalPen?10:(slider.height-height)/2
        width:slider.verticalPen?30:slider.width-20
        height:slider.verticalPen?slider.height-20:30
        vertical:slider.verticalPen;mirrored:slider.mirrored
        focused:slider.visualFocus;tickGroup:slider.tickGroup
        fraction:slider.services.sliderFraction(slider.setting,slider.shown)
    }
    handle:Item {
        x:slider.verticalPen?(slider.width-width)/2:6+slider.visualPosition*(slider.width-12-width)
        y:slider.verticalPen?6+slider.visualPosition*(slider.height-12-height):(slider.height-height)/2
        width:slider.verticalPen?38:8;height:slider.verticalPen?8:38
    }
}
