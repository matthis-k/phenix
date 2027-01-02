pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Phenix.Style as Style
import "SettingsSpacing.js" as SettingGap

// The controls for whatever settings the current pattern declares, in its
// order and groups. Each kind of setting has one look, decided here.
ColumnLayout {
    id:panel
    required property var services
    required property var source
    required property Style.Tones tones
    property bool editable:true
    signal paintRequested(string key)

    spacing:SettingGap.section

    // Neighboring exact numbers share a row.
    function rows(settings) {
        const rows=[]
        for(const setting of settings){
            const type=setting.kind.type,last=rows[rows.length-1]
            const boxes=type==="number"&&setting.advanced
            if(boxes&&last?.type==="boxes")last.settings.push(setting)
            else rows.push({type:boxes?"boxes":type,settings:[setting]})
        }
        return rows
    }
    function controlFor(type) {
        return ({number:slider,boxes:numberBoxes,page_paint:paint,choice:choices})[type]||null
    }

    component SettingLabel:Label {
        Layout.fillWidth:true;Layout.leftMargin:6
        color:panel.services.uiOnSurface
    }

    Repeater {
        model:panel.source.pattern.groups
        delegate:ColumnLayout {
            id:group
            required property var modelData
            Layout.fillWidth:true
            spacing:SettingGap.inline
            Label {
                visible:text!==""
                Layout.fillWidth:true;Layout.leftMargin:6
                text:group.modelData.label
                color:panel.services.uiOnSurfaceVariant;font.pixelSize:12;font.weight:Font.Medium
                Accessible.role:Accessible.Heading
            }
            Repeater {
                model:panel.rows(group.modelData.settings)
                delegate:Loader {
                    required property var modelData
                    Layout.fillWidth:true
                    sourceComponent:panel.controlFor(modelData.type)
                }
            }
        }
    }

    Component {
        id:slider
        ColumnLayout {
            id:numberRow
            readonly property var setting:parent.modelData.settings[0]
            spacing:SettingGap.inline
            RowLayout {
                Layout.fillWidth:true
                SettingLabel {text:numberRow.setting.label}
                Label {Layout.rightMargin:6;text:control.shownText;color:panel.services.uiOnSurfaceVariant}
            }
            PageSettingSlider {
                id:control
                objectName:"pagePatternSetting-"+numberRow.setting.key
                services:panel.services;source:panel.source;setting:numberRow.setting
                editable:panel.editable
                tickGroup:"page-menu"
                Layout.fillWidth:true;Layout.preferredHeight:panel.services.touchTarget
            }
        }
    }
    Component {
        id:numberBoxes
        RowLayout {
            id:boxes
            readonly property var settings:parent.modelData.settings
            Repeater {
                model:boxes.settings
                delegate:RowLayout {
                    id:cell
                    required property var modelData
                    required property int index
                    Layout.fillWidth:true;Layout.preferredWidth:1
                    Label {visible:cell.index>0;text:"×";color:panel.services.uiOnSurfaceVariant}
                    SpinBox {
                        id:box
                        readonly property var setting:cell.modelData
                        // Whole numbers inside, one decimal outside.
                        readonly property int steps:setting.integer?1:10
                        objectName:"pagePatternSetting-"+setting.key
                        Accessible.name:setting.compact?.unit?qsTr("%1 in %2").arg(setting.label).arg(setting.compact.unit):setting.label
                        enabled:panel.editable
                        Layout.fillWidth:true;Layout.minimumWidth:0
                        implicitHeight:panel.services.touchTarget
                        from:Math.ceil(setting.kind.min*steps);to:Math.floor(setting.kind.max*steps)
                        stepSize:setting.integer?1:5;editable:true
                        value:Math.round(panel.source.values[setting.key]*steps)
                        textFromValue:(value,locale)=>Number(value/steps).toLocaleString(locale,"f",setting.integer?0:1)
                        valueFromText:(text,locale)=>{
                            try{return Math.round(Number.fromLocaleString(locale,text.trim())*steps)}catch(e){return box.value}
                        }
                        validator:DoubleValidator{
                            bottom:box.setting.kind.min;top:box.setting.kind.max
                            decimals:box.setting.integer?0:1;notation:DoubleValidator.StandardNotation
                        }
                        onValueModified:{
                            panel.source.store({[setting.key]:value/steps})
                            value=Qt.binding(()=>Math.round(panel.source.values[setting.key]*steps))
                        }
                    }
                }
            }
            Label {
                visible:text!==""
                text:boxes.settings[0].compact?.unit||""
                Layout.rightMargin:6;color:panel.services.uiOnSurfaceVariant
            }
        }
    }
    Component {
        id:paint
        Style.ActionRow {
            id:paintRow
            readonly property var setting:parent.modelData.settings[0]
            objectName:"pagePatternSetting-"+setting.key
            tones:panel.tones
            minimumTarget:panel.services.touchTarget
            titlePixelSize:15
            padding:6
            flat:true;submenu:true;penActivation:true
            enabled:panel.editable
            text:setting.label
            Accessible.name:panel.source.title(setting)
            leading:Component {
                Rectangle {
                    implicitWidth:26;implicitHeight:26;radius:6
                    color:panel.source.paint(paintRow.setting)
                    border.width:1;border.color:panel.services.uiIndicator
                }
            }
            onClicked:panel.paintRequested(setting.key)
        }
    }
    Component {
        id:choices
        ColumnLayout {
            id:choiceRow
            readonly property var setting:parent.modelData.settings[0]
            readonly property var options:setting.kind.choices
            spacing:SettingGap.inline
            SettingLabel {text:choiceRow.setting.label}
            Style.ChoiceGroup {
                objectName:"pagePatternSetting-"+choiceRow.setting.key
                objectNamePrefix:objectName+"-"
                tones:panel.tones
                touchTarget:panel.services.touchTarget
                Layout.fillWidth:true
                enabled:panel.editable
                Accessible.name:panel.source.title(choiceRow.setting)
                model:choiceRow.options.map(option=>option[0])
                currentIndex:choiceRow.options.findIndex(option=>option[1]===panel.source.state.values?.[choiceRow.setting.key])
                onActivated:index=>panel.source.store({[choiceRow.setting.key]:choiceRow.options[index][1]})
                onHoveredChoice:index=>{
                    if(index<0)panel.source.clear()
                    else if(panel.editable)panel.source.preview({[choiceRow.setting.key]:choiceRow.options[index][1]})
                }
            }
        }
    }
}
