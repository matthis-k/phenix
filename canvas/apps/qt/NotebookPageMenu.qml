pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Phenix.Style as Style
import "SettingsSpacing.js" as SettingGap

// Everything that can be done to one page. The page list opens it with its
// actions first; the quick strip opens one editor directly. Choices apply
// to the real page at once, which stays in view beside the menu.
Popup {
    id:menu
    required property var services
    required property var surface
    // The notebook panel: page list, selection and labels.
    required property var book
    required property Style.Tones tones
    property bool rightDock:false
    signal renameRequested(string id)
    signal deleteRequested(string id)
    signal otherSizeRequested()

    popupType:Popup.Item
    focus:true
    closePolicy:Popup.CloseOnEscape|Popup.CloseOnPressOutside
    padding:0
    property string section:""
    // Opened by the quick strip: one editor, no list to go back to.
    property bool direct:false
    property real anchorY:0
    readonly property real gap:10
    readonly property real panelEdge:rightDock?services.guidanceRight:services.guidanceLeft
    readonly property real room:parent?(rightDock?panelEdge:parent.width-panelEdge)-gap-8:0
    readonly property real listWidth:Math.min(280,(parent?.width??320)-16)
    readonly property real editorWidth:Math.min(328,(parent?.width??336)-16)
    readonly property bool showsEditor:section!==""
    readonly property bool cascade:!direct&&room>=listWidth+editorWidth+8
    readonly property bool showsList:!direct&&(!showsEditor||cascade)
    width:(showsList?listWidth:0)+(showsEditor?editorWidth:0)+(showsList&&showsEditor?8:0)
    height:Math.min((parent?.height??0)-16,Math.max(showsList?actionList.implicitHeight+16:0,showsEditor?editors.implicitHeight+16:0))
    x:parent?Math.max(8,Math.min(parent.width-width-8,rightDock?panelEdge-gap-width:panelEdge+gap)):0
    y:parent?Math.max(8,Math.min(parent.height-height-8,anchorY)):0
    background:Item {}
    enter:Transition {NumberAnimation{property:"opacity";from:0;to:1;duration:100;easing.type:Easing.OutCubic}}

    property string pageId:""
    property string notebookId:""
    readonly property var page:book.allPages.find(p=>p.id===pageId)
    readonly property int pageNumber:book.allPages.findIndex(p=>p.id===pageId)+1
    readonly property bool valid:!!page&&notebookId===surface.notebookPages.id&&book.canManage
    onValidChanged:if(!valid&&opened)close()
    readonly property bool editable:valid&&!page.hidden
    readonly property bool removable:valid&&(page.hidden||book.pages.length>1)
    readonly property bool targetActive:editable&&pageId===surface.notebookPages.active
    onTargetActiveChanged:if(opened&&showsEditor&&!targetActive)close()
    function clearPreviews() {
        surface.clearPaperColorPreview()
        surface.clearPatternPreview()
    }
    onSectionChanged:clearPreviews()
    // The press outside that closes an editor may be on the tile that opened
    // it. The tile reads this to not open it again on release.
    property string justClosed:""
    onAboutToHide:{
        clearPreviews()
        justClosed=direct?section:""
        Qt.callLater(()=>{justClosed=""})
    }
    onClosed:{section="";direct=false}

    function present(id,anchor) {
        pageId=id
        notebookId=surface.notebookPages.id
        anchorY=anchor.mapToItem(parent,0,0).y
        colorSelector.resetMode()
        open()
    }
    function begin(id,anchor) {
        section="";direct=false
        present(id,anchor)
    }
    // Tapping the same tile again closes its editor.
    function toggleEditor(action,anchor) {
        if(opened&&direct&&section===action){close();return}
        direct=true
        present(surface.notebookPages.active,anchor)
        edit(action)
    }
    function edit(action) {
        if(!editable)return
        if(section===action){if(!direct)section="";return}
        // Editors change the page in view, so bring the right one there.
        if(pageId!==surface.notebookPages.active&&!surface.selectNotebookPage(pageId))return
        section=action
        if(action==="color"||action==="rule")colorSelector.reload()
    }
    function setPattern(change) {
        if(targetActive)services.applyPaperStyle(Object.assign({},services.paperStyle,change),false)
    }
    function setSize(options) {
        if(targetActive)surface.setNotebookPageSize(options)
    }

    component MenuRow:Style.ActionRow {
        id:entry
        property string section:""
        tones:menu.tones
        minimumTarget:menu.services.touchTarget
        titlePixelSize:15
        Layout.fillWidth:true
        padding:8
        flat:true
        branchActive:highlighted||(section!==""&&(menu.section===section||section==="pattern"&&menu.section==="rule"))
        submenu:section!==""
        trailingTextColor:menu.services.uiOnSurfaceVariant
        penActivation:true
        signal triggered()
        onClicked:{
            if(section!==""){menu.edit(section);return}
            menu.close()
            triggered()
        }
    }
    component IconAction:ToolButton {
        id:action
        property string glyph:""
        property color ink:menu.services.uiOnSurface
        signal triggered()
        Layout.fillWidth:true;Layout.preferredWidth:1;Layout.minimumWidth:0
        implicitHeight:58
        padding:4
        Accessible.name:text
        background:Rectangle {
            radius:10
            color:Qt.alpha(action.ink,action.down?.14:action.hovered?.07:0)
            border.width:action.visualFocus?2:0;border.color:menu.services.uiFocus
        }
        contentItem:Column {
            spacing:4
            opacity:action.enabled?1:.38
            CanvasToolIcon {
                anchors.horizontalCenter:parent.horizontalCenter
                theme:menu.services;svg:action.glyph;ink:action.ink
                width:22;height:22
            }
            Label {
                width:parent.width
                text:action.text;color:action.ink
                font.pixelSize:12;horizontalAlignment:Text.AlignHCenter;elide:Text.ElideRight
            }
        }
        onClicked:{menu.close();triggered()}
        TapHandler {
            acceptedDevices:PointerDevice.Stylus|PointerDevice.Airbrush
            acceptedPointerTypes:PointerDevice.Pen|PointerDevice.Eraser
            gesturePolicy:TapHandler.DragThreshold
            onTapped:action.click()
        }
    }
    component Divider:Rectangle {Layout.fillWidth:true;implicitHeight:1;color:menu.services.uiOutline}
    component Choices:Style.ChoiceGroup {
        tones:menu.tones
        touchTarget:menu.services.touchTarget
        Layout.fillWidth:true
    }

    contentItem:RowLayout {
        spacing:8
        layoutDirection:menu.rightDock?Qt.RightToLeft:Qt.LeftToRight
        CanvasScrollView {
            id:listScroll
            visible:menu.showsList
            Layout.preferredWidth:menu.listWidth
            Layout.preferredHeight:Math.min(menu.height,actionList.implicitHeight+16)
            Layout.alignment:Qt.AlignTop
            padding:8
            contentWidth:availableWidth
            background:Style.Surface {tones:menu.tones;color:menu.services.uiContainer;border.color:menu.services.uiOutline;border.width:1}
            ColumnLayout {
                id:actionList
                width:listScroll.availableWidth
                spacing:2
                Label {
                    Layout.fillWidth:true;Layout.leftMargin:8;Layout.minimumHeight:32
                    text:menu.page?.title||qsTr("Page %1").arg(menu.pageNumber)
                    color:menu.services.uiOnSurfaceVariant;elide:Text.ElideRight;font.weight:Font.Medium
                    verticalAlignment:Text.AlignVCenter
                    Accessible.role:Accessible.Heading
                }
                MenuRow {objectName:"pageContextColor";section:"color";text:qsTr("Color");enabled:menu.editable}
                MenuRow {
                    objectName:"pageContextPattern";section:"pattern";text:qsTr("Pattern");enabled:menu.editable
                    trailingText:menu.page?menu.book.patternLabel(menu.page):""
                }
                MenuRow {
                    objectName:"editNotebookPageButton";section:"size";text:qsTr("Size");enabled:menu.editable
                    trailingText:menu.page?menu.book.compactSheetLabel(menu.page):""
                }
                MenuRow {
                    id:hiddenRow
                    readonly property bool marked:!!menu.page?.hidden
                    objectName:"pageContextHidden";text:qsTr("Hidden")
                    enabled:menu.removable
                    Accessible.checkable:true;Accessible.checked:marked
                    trailing:Component {
                        Rectangle {
                            implicitWidth:22;implicitHeight:22;radius:6
                            color:hiddenRow.marked?menu.services.uiPrimary:"transparent"
                            border.width:hiddenRow.marked?0:1.5;border.color:menu.services.uiOnSurfaceVariant
                            CanvasToolIcon {
                                anchors.centerIn:parent;width:16;height:16
                                visible:hiddenRow.marked
                                theme:menu.services;svg:"M 5.5 12 L 10 16.5 L 19 7.5";ink:menu.services.uiSurface
                            }
                        }
                    }
                    onTriggered:menu.surface.setNotebookPagesHidden([menu.pageId],!marked)
                }
                Divider {}
                MenuRow {
                    objectName:"renamePageButton";text:qsTr("Rename");enabled:menu.valid
                    onTriggered:menu.renameRequested(menu.pageId)
                }
                MenuRow {
                    objectName:"pageContextBookmark";enabled:menu.valid
                    text:menu.page?.bookmarked?qsTr("Remove bookmark"):qsTr("Bookmark")
                    onTriggered:menu.surface.setNotebookPageBookmarked(menu.pageId,!menu.page.bookmarked)
                }
                MenuRow {
                    objectName:"duplicateNotebookPage";text:qsTr("Duplicate");enabled:menu.editable
                    onTriggered:if(menu.surface.duplicateNotebookPage(menu.pageId))menu.book.showActivePage()
                }
                Divider {}
                RowLayout {
                    Layout.fillWidth:true
                    spacing:2
                    IconAction {
                        objectName:"pageContextCopy";text:qsTr("Copy");enabled:menu.valid
                        glyph:menu.services.presenterGlyphs.copy
                        onTriggered:menu.surface.copyNotebookPages([menu.pageId])
                    }
                    IconAction {
                        objectName:"pageContextCut";text:qsTr("Cut");enabled:menu.valid&&menu.book.allPages.length>1
                        glyph:menu.services.presenterGlyphs.cut
                        onTriggered:menu.surface.cutNotebookPages([menu.pageId])
                    }
                    IconAction {
                        objectName:"pageContextPaste";text:qsTr("Paste")
                        Accessible.description:qsTr("Paste after this page")
                        enabled:menu.valid&&!!menu.book.clipboard&&!menu.book.cutIds.includes(menu.pageId)
                        glyph:menu.services.presenterGlyphs.paste
                        onTriggered:menu.surface.pasteNotebookPages(menu.pageId)
                    }
                    Rectangle {Layout.leftMargin:6;Layout.rightMargin:6;implicitWidth:1;implicitHeight:34;color:menu.services.uiOutline}
                    IconAction {
                        objectName:"pageContextDelete";text:qsTr("Delete");enabled:menu.removable
                        glyph:menu.services.presenterGlyphs.trash;ink:menu.services.uiDanger
                        onTriggered:menu.deleteRequested(menu.pageId)
                    }
                }
            }
        }
        CanvasScrollView {
            id:editorScroll
            visible:menu.showsEditor
            Layout.preferredWidth:menu.editorWidth
            Layout.preferredHeight:Math.min(menu.height,editors.implicitHeight+16)
            Layout.alignment:Qt.AlignTop
            padding:8
            contentWidth:availableWidth
            background:Style.Surface {tones:menu.tones;color:menu.services.uiSurface;border.color:menu.services.uiOutline;border.width:1}
            ColumnLayout {
                id:editors
                width:editorScroll.availableWidth
                spacing:SettingGap.inline
                RowLayout {
                    Layout.fillWidth:true
                    CanvasRailButton {
                        objectName:"pageAppearanceBack"
                        readonly property bool fromPattern:menu.section==="rule"&&!menu.direct
                        visible:fromPattern||!menu.direct&&!menu.cascade
                        services:menu.services
                        glyph:menu.services.presenterGlyphs.chevronLeft
                        label:qsTr("Back")
                        onClicked:if(fromPattern)menu.edit("pattern");else menu.section=""
                        TapHandler {
                            acceptedDevices:PointerDevice.Stylus|PointerDevice.Airbrush
                            acceptedPointerTypes:PointerDevice.Pen|PointerDevice.Eraser
                            onTapped:parent.click()
                        }
                    }
                    Label {
                        Layout.fillWidth:true;Layout.leftMargin:6;Layout.minimumHeight:32
                        verticalAlignment:Text.AlignVCenter
                        text:({color:qsTr("Page color"),rule:qsTr("Pattern color"),
                            pattern:qsTr("Page pattern"),size:qsTr("Page size")})[menu.section]||""
                        color:menu.services.uiOnSurface;font.weight:Font.Medium
                        Accessible.role:Accessible.Heading
                    }
                }
                ColumnLayout {
                    id:colorEditor
                    readonly property bool forPattern:menu.section==="rule"
                    readonly property string key:forPattern?"pattern":"paper"
                    readonly property var authored:menu.surface.documentPaint.catalog?.[key]
                    readonly property var slots:menu.services.documentSlotKeys
                    visible:menu.section==="color"||forPattern
                    Layout.fillWidth:true
                    spacing:SettingGap.inline
                    function store(rgb,slot) {
                        if(!menu.opened||!visible||!menu.targetActive)return
                        const draft=menu.services.paintDraft()
                        const paint=rgb?{slot:slot||null,fallback:Array.from(rgb)}:null
                        if(JSON.stringify(draft[key]??null)!==JSON.stringify(paint)){
                            draft[key]=paint
                            menu.surface.setDocumentPaint(draft)
                        }
                        menu.clearPreviews()
                        colorSelector.reload()
                    }
                    Choices {
                        objectName:"pageColorSource"
                        objectNamePrefix:"pageColorSource-"
                        Accessible.name:qsTr("Color source")
                        minimumCellWidth:96
                        model:[colorEditor.forPattern?qsTr("Automatic"):qsTr("Follow theme"),qsTr("Own color")]
                            .concat(colorEditor.slots.map(slot=>menu.services.documentSlot(slot).label))
                        currentIndex:!colorEditor.authored?0:!colorEditor.authored.slot?1:
                            colorEditor.slots.includes(colorEditor.authored.slot)?2+colorEditor.slots.indexOf(colorEditor.authored.slot):-1
                        onActivated:i=>{
                            if(i===0)colorEditor.store(null,null)
                            else if(i===1)colorEditor.store(colorSelector.draft.rgb,null)
                            else colorEditor.store(menu.services.documentSlot(colorEditor.slots[i-2]).rgb,colorEditor.slots[i-2])
                        }
                    }
                    Style.ColorSelector {
                        id:colorSelector
                        Layout.fillWidth:true
                        variant:"full"
                        tones:menu.tones
                        touchTarget:menu.services.touchTarget
                        current:colorEditor.forPattern?menu.surface.patternColor:menu.surface.effectivePaperColor
                        markCurrent:!!colorEditor.authored&&!colorEditor.authored.slot
                        swatches:menu.services.paletteEntries(menu.services.activeColorParameter,menu.services.activePaletteName||"")
                        palettes:menu.services.paletteChoices
                        paletteKey:menu.services.activePaletteName
                        swatchPrefix:"pageColorSwatch-"
                        onPalettePicked:key=>menu.services.selectSwatchPalette(key)
                        onPreviewed:c=>{
                            if(!menu.opened||!menu.targetActive)return
                            if(menu.section==="color")menu.surface.previewPaperColor(c)
                            else if(menu.section==="rule")menu.surface.previewPatternColor(c)
                        }
                        onCommitted:c=>colorEditor.store([c.r,c.g,c.b].map(n=>Math.round(n*255)),null)
                        onCanceled:menu.clearPreviews()
                    }
                }
                ColumnLayout {
                    id:patternEditor
                    readonly property var style:menu.services.paperStyle
                    visible:menu.section==="pattern"
                    Layout.fillWidth:true
                    spacing:SettingGap.inline
                    Choices {
                        objectName:"pagePatternChoices"
                        objectNamePrefix:"pagePatternChoice-"
                        Accessible.name:qsTr("Page pattern")
                        columns:3
                        model:[qsTr("Plain"),qsTr("Ruled"),qsTr("Grid"),qsTr("Hex"),qsTr("Dots")]
                        currentIndex:patternEditor.style.pattern
                        preview:Component {
                            PaperPatternSample {
                                pattern:parent?.choiceIndex??0
                                paper:menu.surface.effectivePaperColor
                                rule:menu.surface.patternColor
                                spacingX:spacing.shownStyle.x;spacingY:spacing.shownStyle.y
                            }
                        }
                        onActivated:index=>menu.setPattern({pattern:index})
                        // With a mouse or a hovering pen, the page shows it before the click.
                        onHoveredChoice:index=>{
                            if(index<0)menu.surface.clearPatternPreview()
                            else if(menu.targetActive)menu.surface.previewPaperStyle(Object.assign({},patternEditor.style,{pattern:index}))
                        }
                    }
                    RowLayout {
                        visible:patternEditor.style.pattern>0
                        Layout.fillWidth:true;Layout.topMargin:SettingGap.inline
                        Label {Layout.fillWidth:true;Layout.leftMargin:6;text:qsTr("Spacing");color:menu.services.uiOnSurface}
                        Label {Layout.rightMargin:6;text:spacing.shownText;color:menu.services.uiOnSurfaceVariant}
                    }
                    PageSpacingSlider {
                        id:spacing
                        objectName:"pagePatternSpacing"
                        visible:patternEditor.style.pattern>0
                        services:menu.services
                        paperStyle:patternEditor.style
                        editable:menu.targetActive
                        tickGroup:"page-menu"
                        Layout.fillWidth:true;Layout.preferredHeight:menu.services.touchTarget
                        onPreviewed:style=>menu.surface.previewPaperStyle(style)
                        onCommitted:style=>{if(menu.opened)menu.services.applyPaperStyle(style,false);menu.surface.clearPatternPreview()}
                    }
                    // Grids and dots may be uneven.
                    RowLayout {
                        visible:patternEditor.style.pattern===2||patternEditor.style.pattern===4
                        Layout.fillWidth:true
                        component MillimetreBox:SpinBox {
                            id:box
                            required property string axis
                            Layout.fillWidth:true;Layout.preferredWidth:1;Layout.minimumWidth:0
                            implicitHeight:menu.services.touchTarget
                            // Tenths of a millimetre.
                            from:22;to:1354;stepSize:5;editable:true
                            value:Math.round(patternEditor.style[axis]/spacing.unitsPerMillimetre*10)
                            textFromValue:(value,locale)=>Number(value/10).toLocaleString(locale,"f",1)
                            valueFromText:(text,locale)=>{
                                try{return Math.round(Number.fromLocaleString(locale,text.trim())*10)}catch(e){return box.value}
                            }
                            validator:DoubleValidator{bottom:2.2;top:135.4;decimals:1;notation:DoubleValidator.StandardNotation}
                            onValueModified:menu.setPattern({[axis]:value/10*spacing.unitsPerMillimetre})
                        }
                        MillimetreBox {objectName:"pagePatternSpacingX";axis:"x";Accessible.name:qsTr("Column width in millimetres")}
                        Label {text:"×";color:menu.services.uiOnSurfaceVariant}
                        MillimetreBox {objectName:"pagePatternSpacingY";axis:"y";Accessible.name:qsTr("Row height in millimetres")}
                        Label {text:"mm";Layout.rightMargin:6;color:menu.services.uiOnSurfaceVariant}
                    }
                    MenuRow {
                        objectName:"pageContextPatternColor"
                        visible:!menu.direct&&patternEditor.style.pattern>0
                        section:"rule";text:qsTr("Pattern color")
                        leading:Component {
                            Rectangle {
                                implicitWidth:26;implicitHeight:26;radius:6
                                color:menu.surface.patternColor;border.width:1;border.color:menu.services.uiIndicator
                            }
                        }
                    }
                }
                ColumnLayout {
                    id:sizeEditor
                    readonly property var page:menu.page
                    readonly property bool finite:(page?.width_mm||0)>0
                    readonly property bool landscape:finite&&page.width_mm>page.height_mm
                    readonly property var formats:[null,3,4,5,6]
                    readonly property int format:{
                        if(!finite)return 0
                        const match=/^A(\d+) /.exec(menu.book.sheetLabel(page))
                        const index=match?formats.indexOf(Number(match[1])):-1
                        return index<0?formats.length:index
                    }
                    visible:menu.section==="size"
                    Layout.fillWidth:true
                    spacing:SettingGap.inline
                    Choices {
                        objectNamePrefix:"pageSizeChoice-"
                        Accessible.name:qsTr("Page size")
                        columns:3
                        previewHeight:52
                        model:[qsTr("Infinite")].concat(sizeEditor.formats.slice(1).map(n=>"DIN A"+n),[qsTr("Other…")])
                        currentIndex:sizeEditor.format
                        preview:Component {
                            Item {
                                id:sizePreview
                                readonly property int index:parent?.choiceIndex??0
                                readonly property var shortSide:[0,46,38,31,25]
                                PageShape {
                                    anchors.centerIn:parent
                                    readonly property real small:sizePreview.shortSide[sizePreview.index]||30
                                    readonly property bool other:sizePreview.index===sizeEditor.formats.length
                                    // Sheets keep their relative sizes, so A3 looks larger than A6.
                                    height:sizePreview.index===0||other?40:sizeEditor.landscape?small:small*1.1
                                    width:height*(pageWidth>0?pageWidth/pageHeight:1.2)
                                    pageWidth:sizePreview.index===0?0:other?1.1:sizeEditor.landscape?297:210
                                    pageHeight:sizePreview.index===0?0:other?1:sizeEditor.landscape?210:297
                                    ink:menu.services.uiOnSurface
                                    text:sizePreview.index===0?"∞":other?"…":""
                                }
                            }
                        }
                        onActivated:index=>{
                            if(index===sizeEditor.formats.length){menu.close();menu.otherSizeRequested()}
                            else if(index===0)menu.setSize({size:"infinite"})
                            else menu.setSize({size:"iso",number:sizeEditor.formats[index],landscape:sizeEditor.landscape})
                        }
                    }
                    Choices {
                        objectNamePrefix:"pageOrientation-"
                        Accessible.name:qsTr("Page orientation")
                        visible:sizeEditor.finite&&sizeEditor.page.width_mm!==sizeEditor.page.height_mm
                        model:[qsTr("Portrait"),qsTr("Landscape")]
                        currentIndex:sizeEditor.landscape?1:0
                        onActivated:index=>{
                            if((index===1)!==sizeEditor.landscape)
                                menu.setSize({size:"custom",width_mm:sizeEditor.page.height_mm,height_mm:sizeEditor.page.width_mm})
                        }
                    }
                    Label {
                        Layout.fillWidth:true;Layout.leftMargin:6;Layout.rightMargin:6
                        text:qsTr("Ink outside a smaller page is kept.")
                        wrapMode:Text.WordWrap;font.pixelSize:12;color:menu.services.uiOnSurfaceVariant
                    }
                }
            }
        }
    }
}
