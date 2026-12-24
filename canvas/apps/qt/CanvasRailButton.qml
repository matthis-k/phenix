import QtQuick
import QtQuick.Controls
import QtQuick.Shapes

ToolButton {
    required property var services
    id: iconButton
    property string glyph: ""
    property string label: ""
    property string caption: label
    property bool hasVariants:false
    property bool previewed:false
    property bool showVariantLabel:false
    property bool stackedVariantLabel:false
    property bool compactRootLabel:false
    readonly property int compactIconHeight: height<52 ? 28 : 32
    property var toolColor:null
    property string glyphColorSample:""
    readonly property string toolColorHex:services.hex(toolColor)
    implicitWidth:services.touchTarget;implicitHeight:services.touchTarget
    hoverEnabled:true
    Accessible.name:label
    Accessible.checkable:checkable || checked
    Accessible.checked:checked
    contentItem:Item {
        opacity:iconButton.enabled?1:0.38
        Item {
        anchors.horizontalCenter:parent.horizontalCenter
        anchors.top:parent.top
        width:iconButton.stackedVariantLabel?Math.min(services.touchTarget,parent.width):iconButton.showVariantLabel?Math.min(services.touchTarget,parent.width):parent.width
        height:iconButton.compactRootLabel?iconButton.compactIconHeight:iconButton.stackedVariantLabel?width:iconButton.showVariantLabel?36:parent.height
        CanvasToolIcon {
            theme:iconButton.services
            id:buttonGlyph
            objectName:"glyph-"+iconButton.objectName
            anchors.centerIn:parent
            svg:iconButton.glyph
            colorSample:iconButton.glyphColorSample
            // The expanded family tile has room for a legible brush
            // silhouette; don't grow the compact root or other icons.
            width:iconButton.stackedVariantLabel&&!iconButton.compactRootLabel&&colorSample.length>0?30:24
            height:width
            sampleColorHex:iconButton.toolColorHex
            sampleBackdrop:iconButton.checked?services.uiSelected:services.uiSurface
            visible:svg.length>0
            ink:colorSample.length>0?services.uiOnSurface:(iconButton.checked?services.uiPrimary:services.uiOnSurface)
        }
        Label {anchors.centerIn:parent;text:iconButton.label.slice(0,2);visible:!iconButton.glyph;color:services.uiOnSurface}
        // Independent corner overlays, with no hit targets or layout width.
        Rectangle {
            objectName:"toolColorIndicator"
            visible:!buttonGlyph.colorSampleVisible&&iconButton.toolColor!==null&&iconButton.toolColor!==undefined
            anchors.left:parent.left;anchors.bottom:parent.bottom
            anchors.leftMargin:2;anchors.bottomMargin:2
            width:12;height:8;radius:1
            color:services.rgb(iconButton.toolColor)
            border.width:1;border.color:services.uiOnSurfaceVariant
        }
        // Variant affordance is part of the icon, not another button.
        Shape {
            visible:iconButton.hasVariants
            anchors.right:parent.right;anchors.bottom:parent.bottom
            anchors.rightMargin:2;anchors.bottomMargin:2
            width:7;height:7
            preferredRendererType:Shape.CurveRenderer
            antialiasing:true
            ShapePath {
                strokeWidth:0;strokeColor:"transparent";fillColor:services.uiIndicator
                startX:7;startY:0
                PathLine{x:7;y:7} PathLine{x:0;y:7} PathLine{x:7;y:0}
            }
        }
        }
        Label {
            objectName:"variantLabel-"+iconButton.objectName
            visible:iconButton.showVariantLabel||iconButton.stackedVariantLabel
            x:0
            width:parent.width
            y:iconButton.compactRootLabel?iconButton.compactIconHeight+1:iconButton.stackedVariantLabel?Math.min(services.touchTarget,parent.width):37
            height:Math.max(0,parent.height-y)
            text:iconButton.caption
            font.pixelSize:11
            font.weight:iconButton.checked?Font.DemiBold:Font.Normal
            fontSizeMode:Text.Fit
            minimumPixelSize:9
            wrapMode:iconButton.compactRootLabel?Text.NoWrap:Text.WordWrap;maximumLineCount:iconButton.compactRootLabel?1:2;elide:Text.ElideRight
            horizontalAlignment:Text.AlignHCenter;color:services.uiOnSurface
        }
    }
    background:Item {
        Rectangle {
            anchors.fill:parent;anchors.margins:iconButton.stackedVariantLabel?2:4
            radius:(iconButton.showVariantLabel||iconButton.stackedVariantLabel)?10:20
            color:iconButton.checked?services.uiSelected:"transparent"
            border.width:iconButton.checked&&iconButton.stackedVariantLabel?1:0
            border.color:services.uiFocus
        }
        Rectangle {
            anchors.fill:parent;anchors.margins:iconButton.stackedVariantLabel?2:4
            radius:(iconButton.showVariantLabel||iconButton.stackedVariantLabel)?10:20
            color:services.uiOnSurface
            opacity:!iconButton.enabled?0:iconButton.down?0.12:iconButton.activeFocus?0.10:iconButton.hovered?0.08:0
        }
        Rectangle {
            anchors.fill:parent;anchors.margins:2
            radius:(iconButton.showVariantLabel||iconButton.stackedVariantLabel)?12:22;color:"transparent";border.width:iconButton.activeFocus||iconButton.previewed?2:0;border.color:services.uiFocus
        }
    }
    ToolTip.text:label
    ToolTip.visible:Qt.platform.os!=="android" && hovered && !down && !services.sidebarResizing
    ToolTip.delay:600
}
