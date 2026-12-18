import QtQuick

Item {
    required property var services
    id:previewTrack
    property string toolId:""
    property var descriptor:({})
    property var values:({})
    property bool vertical:false
    property bool sample:false
    property bool showFrame:true
    property bool showFitMarker:true
    property bool helpIllustration:false
    property int sampleHeight:64
    property bool previewEnabled:true
    property real fraction:0
    readonly property var contextValues:values||({})
    readonly property string previewTarget:services.previewContext+"|"+toolId+"|"+(descriptor.key||"")+"|"+Math.round(strokeImage.width)+"x"+Math.round(strokeImage.height)
    readonly property string signature:{
        let v=Object.assign({},contextValues)
        if(!sample)delete v[descriptor.key]
        return previewTarget+"|"+JSON.stringify(v)
    }
    readonly property alias rendered:strokeImage.frame
    property string renderedSignature:""
    property real previewScale:1
    readonly property bool fitted:strokeImage.hasFrame && previewScale<1-0.0001
    readonly property bool renderedPreview:strokeImage.hasFrame
    Accessible.description:fitted?"Stroke fitted to track; reference scale "+Number(previewScale.toPrecision(3)):"Stroke at fixed reference scale; reference input"
    function schedule(){
        if((visible || sample) && previewEnabled && (sample || (descriptor.kind && descriptor.kind.type==="number")) && toolId)
            services.requestPreview(previewTrack)
    }
    function previewRequest(){
        return {tool:toolId,key:sample?"":descriptor.key,values:contextValues,width:Math.round(strokeImage.width),height:Math.round(strokeImage.height)}
    }
    function setPreviewFrame(frame){
        if(frame===undefined || frame===null)strokeImage.frame=undefined
        else strokeImage.frame=frame
    }
    onSignatureChanged:schedule()
    onToolIdChanged:{setPreviewFrame(undefined);renderedSignature="";schedule()}
    onVisibleChanged:schedule()
    onPreviewEnabledChanged:schedule()
    Component.onCompleted:schedule()
    Rectangle {
        anchors.fill:parent
        radius:5;color:services.previewPaper;border.color:services.uiOutline
        visible:previewTrack.showFrame && strokeImage.hasFrame
    }
    CanvasPreviewImage {
        id:strokeImage
        anchors.centerIn:parent
        width:previewTrack.vertical?previewTrack.height:previewTrack.width
        height:previewTrack.vertical?previewTrack.width:previewTrack.sample?previewTrack.sampleHeight:previewTrack.height
        rotation:previewTrack.vertical?-90:0
        visible:hasFrame
    }
    CanvasToolIcon {
        theme:services
        anchors.right:parent.right;anchors.top:parent.top
        visible:previewTrack.showFitMarker && previewTrack.fitted
        width:12;height:12
        ink:services.uiOnSurfaceVariant
        svg:"M 12 4 V 20 M 8 8 L 12 4 L 16 8 M 8 16 L 12 20 L 16 16"
    }
    Rectangle {
        anchors.centerIn:parent
        width:previewTrack.vertical?4:parent.width
        height:previewTrack.vertical?parent.height:4
        radius:2;color:services.uiIndicatorTrack
        visible:!previewTrack.sample && !previewTrack.renderedPreview
        Rectangle {
            anchors.left:parent.left;anchors.bottom:parent.bottom
            width:previewTrack.vertical?parent.width:parent.width*previewTrack.fraction
            height:previewTrack.vertical?parent.height*previewTrack.fraction:parent.height
            radius:2;color:services.uiPrimary
        }
    }
}
