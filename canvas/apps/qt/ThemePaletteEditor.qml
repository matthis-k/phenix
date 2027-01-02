import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Phenix.Style as Style
import "ThemePalette.js" as Colors
import "SettingsSpacing.js" as SettingGap

ColumnLayout {
    id: editor
    spacing:SettingGap.related
    required property var paletteEntry
    required property Style.Tones tones
    required property color surface
    required property color muted
    required property color outline
    required property color foreground
    required property color focusOutline
    required property color container
    signal saveTheme(var appearance)
    property var draft: null
    property string variant: "light"
    readonly property bool configured: Colors.hasTheme(paletteEntry)
    readonly property bool validDraft: !!draft && Colors.hasTheme({appearance:draft})
    onPaletteEntryChanged: {
        if (draft && (!paletteEntry || paletteEntry.name!==editingName)) draft=null
    }
    onVisibleChanged:if(!visible)draft=null
    property string editingName:""
    function begin() {
        editingName=paletteEntry.name
        const base=configured?paletteEntry.appearance:{light:Colors.light,dark:Colors.dark}
        draft={light:Object.assign({},base.light),dark:Object.assign({},base.dark)}
        variant="light"
    }
    function editRole(key,value) {
        const updated=Object.assign({},draft[variant],{[key]:value.trim()})
        if(!updated[key]&&Colors.drawingRoles.some(r=>r.key===key))delete updated[key]
        draft=Object.assign({},draft,{[variant]:updated})
    }

    Label {
        Layout.fillWidth:true
        text:qsTr("Optional UI appearance")
        font.bold:true
    }
    Label {
        Layout.fillWidth:true
        color:editor.muted
        wrapMode:Text.WordWrap
        text:editor.configured
            ? qsTr("Light and dark variants available in App Settings. Swatches remain independent.")
            : qsTr("This is a swatch set. Add UI variants to make it available in App Settings.")
    }
    Button {
        objectName:"editThemeVariants"
        visible:!editor.draft
        Layout.fillWidth:true
        text:editor.configured?qsTr("Edit light and dark variants"):qsTr("Add light and dark variants")
        onClicked:editor.begin()
    }
    Style.ChoiceGroup {
        objectName:"themeVariantEditorMode"
        tones:editor.tones
        touchTarget:48
        visible:!!editor.draft
        Layout.fillWidth:true
        model:[qsTr("Light system mode"),qsTr("Dark system mode")]
        currentIndex:editor.variant==="dark"?1:0
        Accessible.name:qsTr("Theme variant to edit")
        onActivated:index=>editor.variant=index===1?"dark":"light"
    }
    Rectangle {
        Layout.fillWidth:true;implicitHeight:48;radius:8
        visible:!!editor.draft
        color:editor.validDraft ? editor.draft[editor.variant].surface : editor.surface
        border.color:editor.outline
        Label {
            anchors.centerIn:parent
            color:editor.validDraft?editor.draft[editor.variant].text:editor.muted
            text:qsTr("UI preview")
        }
        Rectangle {
            visible:editor.validDraft
            anchors.left:parent.left;anchors.leftMargin:14;anchors.verticalCenter:parent.verticalCenter
            width:18;height:18;radius:9
            color:editor.validDraft?editor.draft[editor.variant].accent:"transparent"
        }
    }
    Repeater {
        model:editor.draft?Colors.roles.concat(Colors.drawingRoles):[]
        delegate:RowLayout {
            required property var modelData
            Layout.fillWidth:true
            spacing:SettingGap.inline
            Label {Layout.fillWidth:true;Layout.minimumWidth:0;wrapMode:Text.Wrap;text:parent.modelData.label}
            CanvasSettingField {
                widthSample:"#ffffff"
                surface:editor.container;outline:editor.outline
                foreground:editor.foreground;muted:editor.muted;focusOutline:editor.focusOutline
                objectName:"themeRole-"+parent.modelData.key
                maximumLength:7
                text:editor.draft?(editor.draft[editor.variant][parent.modelData.key]||""):""
                placeholderText:editor.draft&&parent.modelData.fallback
                    ?editor.draft[editor.variant][parent.modelData.fallback]:""
                Accessible.name:parent.modelData.label+" "+qsTr("hex color")
                onTextEdited:editor.editRole(parent.modelData.key,text)
            }
        }
    }
    Label {
        visible:!!editor.draft && !editor.validDraft
        Layout.fillWidth:true;wrapMode:Text.WordWrap
        text:qsTr("Use #RRGGBB colors. Keep UI text and accent readable, and pencil readable on paper.")
    }
    RowLayout {
        Layout.fillWidth:true
        visible:!!editor.draft
        Button { Layout.fillWidth:true; text:qsTr("Cancel");onClicked:editor.draft=null }
        Button {
            Layout.fillWidth:true;objectName:"saveThemeVariants"
            text:qsTr("Save UI variants")
            enabled:editor.validDraft
            onClicked:{editor.saveTheme(editor.draft);editor.draft=null}
        }
    }
    Button {
        objectName:"removeThemeVariants"
        Layout.fillWidth:true
        visible:editor.configured && !editor.draft
        text:qsTr("Remove UI variants")
        onClicked:editor.saveTheme(null)
    }
}
