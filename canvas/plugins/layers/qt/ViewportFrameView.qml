pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import "../../frame-ui/qt" as FrameUi

Item {
    id:root
    required property var services
    required property var chrome
    required property var frame
    objectName:"viewportFrame-"+(frame.id||"")
    property string requestKey:""
    property string status:"loading"
    property bool hasFrame:false
    property int cycles:0
    property int limited:0
    readonly property string previewNotice:cycles>0?qsTr("Loop"):limited>0?qsTr("Limit"):""
    function updateReady(result){
        hasFrame=true
        cycles=result.cycles||0
        limited=result.limited||0
    }
    readonly property string sourceIdentity:JSON.stringify(frame.payload?.target||{})
    readonly property bool compact:height<106 || width<155
    function schedule(){if(visible)refreshTimer.restart()}
    onSourceIdentityChanged:{
        requestKey="";hasFrame=false;status="loading";schedule()
    }
    onVisibleChanged:schedule()
    Component.onCompleted:schedule()
    Connections {
        target:root.services
        function onExtensionSceneChanged(){root.schedule()}
        function onPaperAppearanceChanged(){root.schedule()}
        function onViewportPreviewReady(key,value,status){
            if(key!==root.requestKey)return
            if(status==="stale"){root.schedule();return}
            root.status=status
            if(status==="ready")root.updateReady(root.services.requestViewportPreview(
                root.frame.context,root.frame.id,root.frame.payload.target))
            else root.hasFrame=false
        }
    }
    Timer{
        id:refreshTimer
        interval:90
        onTriggered:{
            if(!root.visible||!root.frame.payload?.target)return
            const result=root.services.requestViewportPreview(root.frame.context,root.frame.id,root.frame.payload.target)
            root.requestKey=result.key||""
            if(result.status==="busy"){restart();return}
            root.status=result.status
            if(result.status==="ready")root.updateReady(result)
            else if(result.status==="missing")root.hasFrame=false
        }
    }
    Rectangle {
        anchors.fill:parent
        anchors.margins:3
        color:root.hasFrame?"transparent":root.chrome.surface
        radius:4
        clip:true
        Label {
            anchors.centerIn:parent
            width:Math.max(1,parent.width-16)
            horizontalAlignment:Text.AlignHCenter;wrapMode:Text.Wrap
            visible:!root.hasFrame
            text:root.status==="missing"?qsTr("Source unavailable"):qsTr("Loading view…")
            color:root.chrome.secondaryText
            font.pixelSize:12
        }
    }
    Rectangle{
            id:header
            objectName:"viewportFrameHeader"
            visible:!root.compact
            y:-36
            width:Math.min(parent.width,Math.max(104,Math.ceil(titleWidth.advanceWidth)+64+notice.width))
            height:36
            radius:6
            color:root.chrome.surface
            TextMetrics{id:titleWidth;text:title.text;font:title.font}
            Label {
                id:title
                anchors.left:parent.left;anchors.leftMargin:10
                anchors.right:notice.left;anchors.rightMargin:4
                anchors.verticalCenter:parent.verticalCenter
                text:root.frame.name||qsTr("Viewport")
                color:root.chrome.text
                font.pixelSize:13;font.weight:Font.DemiBold;elide:Text.ElideRight
            }
            Label {
                id:notice
                objectName:"viewportRecursionBadge"
                anchors.right:openSource.left
                anchors.verticalCenter:parent.verticalCenter
                width:visible?implicitWidth+5:0
                visible:!!root.previewNotice
                text:root.previewNotice
                color:root.chrome.accent
                font.pixelSize:11
                Accessible.description:root.cycles>0
                    ?qsTr("Part of this view points back to itself.")
                    :qsTr("Some nested previews are beyond the preview limit.")
            }
            FrameUi.VectorAction {
                id:openSource
                objectName:"openViewportSource"
                anchors.right:parent.right
                width:44;height:parent.height
                symbol: "external"; iconColor: root.chrome.text;Accessible.name:qsTr("Open source view")
                ToolTip.visible:hovered
                ToolTip.text:Accessible.name
                enabled:root.status==="ready"&&root.chrome.allowInteractiveOverlay
                onClicked:root.services.openViewport(root.frame.payload.target,root.chrome.viewArea)
            }
        }
}
