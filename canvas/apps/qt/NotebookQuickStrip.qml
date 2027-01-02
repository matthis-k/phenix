pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "SettingsSpacing.js" as SettingGap

// The narrow notebook panel: how the current page looks, always visible
// and one tap away from changing. It asks; the host edits the notebook.
ColumnLayout {
    id:strip
    required property var services
    // The current pattern and its values, see PagePatternModel.
    required property var patternSource
    required property color paper
    // One catalog entry, or undefined while no page is open.
    required property var page
    required property string sizeLabel
    required property int position
    required property int count
    required property bool editable
    // The editor that is open beside the strip, if any.
    property string activeSection:""
    // The editor that the current press has just closed.
    property string justClosed:""
    signal editRequested(string section, Item anchor)
    signal addRequested()
    signal addSizeRequested(Item anchor)
    signal pagesRequested()
    signal turnRequested(int delta)

    // Colors stand beside the page color. The first number gets the slider,
    // further settings show their value and open the pattern editor.
    readonly property var quickSettings:patternSource.settings.filter(s=>s.quick)
    readonly property var paints:quickSettings.filter(s=>s.kind.type==="page_paint")
    readonly property var slider:quickSettings.find(s=>s.kind.type==="number")||null
    readonly property var others:quickSettings.filter(s=>s!==slider&&!paints.includes(s))
    spacing:0

    component Tile:ItemDelegate {
        id:tile
        required property string section
        property string caption:""
        property bool marksOpen:true
        readonly property bool open:marksOpen&&strip.activeSection===section
        default property alias preview:slot.data
        property real previewHeight:46
        property string name:section
        objectName:"quickNotebook-"+name
        Layout.fillWidth:true
        implicitHeight:Math.max(strip.services.touchTarget,previewHeight+34)
        enabled:strip.editable
        Accessible.name:caption
        background:Rectangle {
            radius:10
            color:tile.open||tile.down?strip.services.uiSelected:
                tile.hovered?Qt.alpha(strip.services.uiOnSurface,.06):"transparent"
            border.width:tile.open||tile.visualFocus?1:0;border.color:strip.services.uiFocus
        }
        contentItem:Item {
            opacity:tile.enabled?1:.38
            Item {
                id:slot
                anchors.horizontalCenter:parent.horizontalCenter;y:6
                width:50;height:tile.previewHeight
            }
            Label {
                anchors.left:parent.left;anchors.right:parent.right;anchors.top:slot.bottom;anchors.topMargin:4
                text:tile.caption
                horizontalAlignment:Text.AlignHCenter;elide:Text.ElideRight
                font.pixelSize:11;color:strip.services.uiOnSurface
            }
        }
        padding:0
        property bool closes:false
        onPressed:closes=strip.justClosed===section
        onClicked:if(!closes)strip.editRequested(section,tile)
        TapHandler {
            acceptedDevices:PointerDevice.Stylus|PointerDevice.Airbrush
            acceptedPointerTypes:PointerDevice.Pen|PointerDevice.Eraser
            gesturePolicy:TapHandler.DragThreshold
            onPressedChanged:if(pressed)tile.closes=strip.justClosed===tile.section
            onTapped:tile.click()
        }
    }
    component Swatch:Rectangle {
        anchors.centerIn:parent
        width:46;height:46;radius:9
        border.width:1;border.color:strip.services.uiIndicator
        Behavior on color {ColorAnimation{duration:100}}
    }
    component TurnButton:CanvasRailButton {
        required property int delta
        services:strip.services
        Layout.fillWidth:true;Layout.minimumWidth:0
        label:delta<0?qsTr("Previous page"):qsTr("Next page")
        enabled:strip.editable&&strip.position+delta>=1&&strip.position+delta<=strip.count
        onClicked:strip.turnRequested(delta)
        TapHandler {
            acceptedDevices:PointerDevice.Stylus|PointerDevice.Airbrush
            acceptedPointerTypes:PointerDevice.Pen|PointerDevice.Eraser
            onTapped:parent.click()
        }
    }

    CanvasScrollView {
        id:scroll
        objectName:"quickNotebookAppearance"
        Layout.fillWidth:true;Layout.fillHeight:true
        contentWidth:availableWidth
        ColumnLayout {
            width:scroll.availableWidth
            spacing:SettingGap.related
            Tile {
                section:"color";caption:qsTr("Page")
                Accessible.name:qsTr("Page color")
                Swatch {color:strip.paper}
            }
            Repeater {
                model:strip.paints
                delegate:Tile {
                    id:paintTile
                    required property var modelData
                    section:"paint:"+modelData.key;name:modelData.key
                    caption:modelData.compact?.label||modelData.label
                    Accessible.name:strip.patternSource.title(modelData)
                    Swatch {color:strip.patternSource.paint(paintTile.modelData)}
                }
            }
            Tile {
                section:"pattern"
                caption:strip.patternSource.pattern.label
                Accessible.name:qsTr("Page pattern: %1").arg(caption)
                previewHeight:50
                PaperPatternSample {
                    objectName:"quickNotebookPatternPreview"
                    anchors.fill:parent
                    source:strip.patternSource
                    paper:strip.paper
                    layers:strip.patternSource.layers
                }
                Rectangle {anchors.fill:parent;color:"transparent";border.width:1;border.color:strip.services.uiIndicator}
            }
            Loader {
                active:!!strip.slider
                visible:active
                Layout.fillWidth:true;Layout.topMargin:4
                sourceComponent:ColumnLayout {
                    id:quickNumber
                    // Outlives the last number for a moment when the pattern has none.
                    property var setting
                    Binding on setting {value:strip.slider;when:!!strip.slider;restoreMode:Binding.RestoreNone}
                    spacing:SettingGap.related
                    Label {
                        objectName:"quickNotebookSpacingValue"
                        Layout.fillWidth:true
                        text:quickNumber.setting.label+"\n"+numberSlider.shownText
                        horizontalAlignment:Text.AlignHCenter
                        font.pixelSize:12;color:strip.services.uiOnSurface
                    }
                    PageSettingSlider {
                        id:numberSlider
                        objectName:"quickNotebookSpacing"
                        services:strip.services
                        source:strip.patternSource
                        setting:quickNumber.setting
                        editable:strip.editable
                        Layout.alignment:Qt.AlignHCenter
                        Layout.preferredWidth:strip.services.touchTarget;Layout.preferredHeight:116
                        orientation:Qt.Vertical
                    }
                }
            }
            Repeater {
                model:strip.others
                delegate:Tile {
                    id:valueTile
                    required property var modelData
                    readonly property string value:strip.patternSource.text(modelData,strip.patternSource.values[modelData.key]??modelData.default)
                    section:"pattern";name:modelData.key;marksOpen:false
                    caption:modelData.compact?.label||modelData.label
                    Accessible.name:strip.patternSource.title(modelData)+": "+value
                    previewHeight:30
                    Label {
                        anchors.fill:parent
                        text:strip.patternSource.text(valueTile.modelData,strip.patternSource.values[valueTile.modelData.key]??valueTile.modelData.default,false)
                        horizontalAlignment:Text.AlignHCenter;verticalAlignment:Text.AlignVCenter;elide:Text.ElideRight
                        font.pixelSize:18;color:strip.services.uiOnSurface
                    }
                }
            }
            Tile {
                section:"size";caption:qsTr("Size")
                Accessible.name:qsTr("Page size: %1").arg(strip.sizeLabel)
                previewHeight:56
                PageShape {
                    anchors.fill:parent
                    pageWidth:strip.page?.width_mm||0;pageHeight:strip.page?.height_mm||0
                    ink:strip.services.uiOnSurface
                    text:finite?strip.sizeLabel:"∞"
                }
            }
        }
    }
    Rectangle {Layout.fillWidth:true;implicitHeight:1;color:strip.services.uiOutline}
    RowLayout {
        Layout.fillWidth:true
        visible:strip.count>1
        spacing:0
        TurnButton {
            objectName:"quickPreviousPage";delta:-1
            glyph:"M 14.5 6.5 L 9 12 L 14.5 17.5"
        }
        TurnButton {
            objectName:"quickNextPage";delta:1
            glyph:"M 9.5 6.5 L 15 12 L 9.5 17.5"
        }
    }
    ToolButton {
        id:pages
        objectName:"quickNotebookPosition"
        Layout.fillWidth:true
        implicitHeight:36
        text:strip.position+" / "+strip.count
        Accessible.name:qsTr("Page %1 of %2. Show all pages").arg(strip.position).arg(strip.count)
        background:Rectangle {
            radius:10
            color:Qt.alpha(strip.services.uiOnSurface,pages.down?.12:pages.hovered?.06:0)
        }
        contentItem:Label {
            text:pages.text;color:strip.services.uiOnSurface
            horizontalAlignment:Text.AlignHCenter;verticalAlignment:Text.AlignVCenter
            font.pixelSize:14
        }
        onClicked:strip.pagesRequested()
        TapHandler {
            acceptedDevices:PointerDevice.Stylus|PointerDevice.Airbrush
            acceptedPointerTypes:PointerDevice.Pen|PointerDevice.Eraser
            onTapped:pages.click()
        }
    }
    AddPageButton {
        objectName:"quickStripAddPage"
        services:strip.services
        Layout.alignment:Qt.AlignHCenter
        Layout.topMargin:2;Layout.bottomMargin:4
        enabled:strip.editable
        onClicked:strip.addRequested()
        onPressAndHold:strip.addSizeRequested(this)
    }
}
