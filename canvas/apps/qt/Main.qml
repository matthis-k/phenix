import QtQuick
import QtQuick.Controls
import QtQuick.Controls.Material
import QtQuick.Layouts
import QtQuick.Dialogs
import Phenix.Canvas 1.0

ApplicationWindow {
    id: root
    width: 1100
    height: 760
    visible: true
    title: "Phenix Canvas"
    property string toolGroup: "All"
    property var quickMenu: ({})
    property var quickParameters: quickMenu.panel ? quickMenu.panel.parameters.filter(p => p.quick) : []
    property var pendingActions: {
        let result=[]
        if (canvas.interaction.pending && quickMenu.rows_panel)
            for (let row of quickMenu.rows_panel.rows || [])
                if (row.selected)
                    for (let action of row.actions || [])
                        if (action.enabled !== false && action.text) result.push(action)
        return result
    }
    function refreshQuick() {
        quickMenu=canvas.tool ? canvas.menu(canvas.tool) : ({})
    }
    function setQuick(key, value) {
        let values=Object.assign({},quickMenu.panel.values)
        values[key]=value
        canvas.action(canvas.tool,{settings:values})
        canvas.forceActiveFocus()
    }
    function quickLabel(p) {
        let v=quickMenu.panel.values[p.key]
        if (p.kind.type==="choice") {
            let selected=p.kind.choices.find(c=>JSON.stringify(c[1])===JSON.stringify(v))
            return selected ? selected[0] : String(v)
        }
        if (p.kind.type==="color") return "#" + Array.from(v).map(n=>Number(n).toString(16).padStart(2,"0")).join("")
        return p.percentage ? Math.round(v*100)+"%" : String(Number(Number(v).toPrecision(3)))
    }
    Connections {
        target: canvas
        function onToolChanged() { root.refreshQuick() }
        function onToolSettingsChanged() { root.refreshQuick() }
        function onInteractionChanged() { root.refreshQuick() }
    }
    function groups() {
        let names = ["All"]
        for (let t of canvas.tools) {
            let label = t.group ? t.group.label : "Other"
            if (!names.includes(label)) names.push(label)
        }
        return names
    }
    function shownTools() {
        return canvas.tools.filter(t => root.toolGroup === "All" || (t.group ? t.group.label : "Other") === root.toolGroup)
    }
    function openTool(t) {
        if (t.file_input && t.file_input.length) {
            mediaDialog.toolId = t.id
            mediaDialog.open()
        } else if (t.menu && (!t.gesture || canvas.tool === t.id)) {
            settings.toolId = t.id
            settings.menuData = canvas.menu(t.id)
            settings.open()
        } else { canvas.activate(t.id); canvas.forceActiveFocus() }
    }
    Material.theme: Material.System
    CanvasSurface {
        id: canvas
        objectName: "canvasSurface"
        Accessible.role: Accessible.Pane
        Accessible.name: "Drawing surface"
        enabled: !settings.opened && !openDialog.visible && !inputSettings.opened && !contextDialog.opened && !mediaDialog.visible && !quickPopup.opened && !rowAction.opened
        focus: true
        onContextRequested: (sections, position) => { contextDialog.sections = sections; contextDialog.open() }
        anchors.top: dock.bottom
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
    }
    header: ToolBar {
        contentItem: GridLayout {
            columns: root.width < 520 ? 3 : 7
            columnSpacing: 2
            rowSpacing: 0
            ToolButton { text: "Open"; onClicked: openDialog.open() }
            ToolButton { text: "Save"; onClicked: { canvas.save(); canvas.forceActiveFocus() } }
            ToolButton { text: "Undo"; onClicked: { canvas.undo(); canvas.forceActiveFocus() } }
            ToolButton { text: "Redo"; onClicked: { canvas.redo(); canvas.forceActiveFocus() } }
            ToolButton { text: "Input"; onClicked: { inputSettings.draft=JSON.parse(JSON.stringify(canvas.bindings)); inputSettings.open() } }
            ToolButton {
                objectName: "fingerDrawButton"
                text: "Finger ink"
                checkable: true
                checked: canvas.fingerDraw
                onClicked: { canvas.fingerDraw = checked; canvas.forceActiveFocus() }
                Accessible.name: "Finger drawing"
                Accessible.role: Accessible.CheckBox
                Accessible.checkable: true
                Accessible.checked: canvas.fingerDraw
            }
            Label {
                text: canvas.error
                visible: text.length > 0 || root.width >= 520
                color: "#b91c1c"
                elide: Text.ElideRight
                Layout.fillWidth: true
                Layout.columnSpan: root.width < 520 ? 3 : 1
            }
        }
    }
    FileDialog {
        id: openDialog
        nameFilters: ["Canvas documents (*.canvas)"]
        onAccepted: { canvas.open(selectedFile); canvas.forceActiveFocus() }
        onRejected: canvas.forceActiveFocus()
    }
    FileDialog {
        id: mediaDialog
        property string toolId
        title: "Import media"
        nameFilters: ["Images and PDFs (*.png *.jpg *.jpeg *.webp *.bmp *.gif *.pdf)", "All files (*)"]
        onAccepted: { canvas.importFile(toolId,selectedFile); canvas.forceActiveFocus() }
        onRejected: canvas.forceActiveFocus()
    }
    ColumnLayout {
        id: dock
        anchors.top: parent.top
        anchors.left: parent.left
        anchors.right: parent.right
        spacing: 2
        RowLayout {
            Layout.fillWidth: true
            ComboBox {
                model: root.groups()
                onActivated: root.toolGroup = currentText
                Layout.maximumWidth: Math.min(root.width * 0.42,220)
                Accessible.name: "Tool category"
            }
            Label {
                Layout.fillWidth: true
                text: { let t=canvas.tools.find(t => t.id===canvas.tool); return t ? t.label : "" }
                elide: Text.ElideRight
            }
            ToolButton {
                text: "Settings"
                enabled: canvas.tools.some(t => t.id===canvas.tool && t.menu)
                onClicked: {
                    settings.toolId=canvas.tool
                    settings.menuData=canvas.menu(canvas.tool)
                    settings.open()
                }
            }
        }
        ScrollView {
            Layout.fillWidth: true
            Layout.preferredHeight: 54
            ScrollBar.vertical.policy: ScrollBar.AlwaysOff
            Row {
                spacing: 4
                Repeater {
                    model: root.shownTools()
                    delegate: Button {
                        flat: true
                        required property var modelData
                        text: modelData.label
                        highlighted: canvas.tool === modelData.id
                        onClicked: root.openTool(modelData)
                    }
                }
            }
        }
        ScrollView {
            visible: root.quickParameters.length>0 || root.pendingActions.length>0
            Layout.fillWidth: true
            Layout.preferredHeight: visible ? 44 : 0
            ScrollBar.vertical.policy: ScrollBar.AlwaysOff
            Row {
                spacing: 4
                Repeater {
                    model: root.quickParameters
                    delegate: Button {
                        required property var modelData
                        text: modelData.label + ": " + root.quickLabel(modelData)
                        onClicked: {quickPopup.parameter=modelData;quickPopup.open()}
                    }
                }
                Repeater {
                    model: root.pendingActions
                    delegate: Button {
                        required property var modelData
                        text: modelData.label
                        highlighted: true
                        onClicked: {
                            settings.toolId=canvas.tool
                            settings.menuData=root.quickMenu
                            rowAction.openAction(modelData)
                        }
                    }
                }
            }
        }
        RowLayout {
            visible: !!canvas.interaction.hint || !!canvas.interaction.pending
            Layout.fillWidth: true
            Label { text: canvas.interaction.hint || ""; Layout.fillWidth: true; wrapMode: Text.WordWrap }
            Button { text: "Back"; visible: !!canvas.interaction.back; onClicked: { canvas.action(canvas.tool, canvas.interaction.back); canvas.forceActiveFocus() } }
            Button { text: "Confirm"; visible: !!canvas.interaction.confirm; onClicked: { canvas.action(canvas.tool, canvas.interaction.confirm); canvas.forceActiveFocus() } }
            Button { text: "Cancel"; visible: !!canvas.interaction.cancel; onClicked: { canvas.action(canvas.tool, canvas.interaction.cancel); canvas.forceActiveFocus() } }
        }
    }
    Dialog {
        id: quickPopup
        property var parameter: ({})
        property var current: root.quickMenu.panel && parameter.key ? root.quickMenu.panel.values[parameter.key] : null
        property var kind: parameter.kind || ({})
        function choose(v) { root.setQuick(parameter.key,v); close() }
        modal: true
        anchors.centerIn: parent
        width: Math.min(root.width-24,360)
        title: parameter.label || "Quick setting"
        standardButtons: Dialog.Close
        onClosed: canvas.forceActiveFocus()
        contentItem: ColumnLayout {
            Flow {
                Layout.fillWidth: true
                spacing: 4
                Repeater {
                    model: quickPopup.kind.choices || []
                    delegate: Button {
                        required property var modelData
                        property var optionValue: quickPopup.kind.type==="number" ? modelData : modelData[1]
                        text: quickPopup.kind.type==="number" ? (quickPopup.parameter.percentage ? Math.round(modelData*100)+"%" : String(modelData)) : modelData[0]
                        highlighted: JSON.stringify(optionValue)===JSON.stringify(quickPopup.current)
                        onClicked: quickPopup.choose(optionValue)
                    }
                }
            }
            Slider {
                id: quickSlider
                visible: quickPopup.kind.type==="number"
                Layout.fillWidth: true
                from: 0
                to: 1
                function toValue(t) {
                    let lo=quickPopup.kind.min || 0, hi=quickPopup.kind.max || 1
                    let v=quickPopup.parameter.logarithmic && lo>0 ? lo*Math.pow(hi/lo,t) : lo+(hi-lo)*t
                    return quickPopup.parameter.integer ? Math.round(v) : v
                }
                function fromValue(v) {
                    let lo=quickPopup.kind.min || 0, hi=quickPopup.kind.max || 1
                    return hi===lo ? 0 : quickPopup.parameter.logarithmic && lo>0 ? Math.log(Math.max(lo,v)/lo)/Math.log(hi/lo) : (v-lo)/(hi-lo)
                }
                value: fromValue(Number(quickPopup.current)||0)
                onMoved: quickValue.text=String(Number(toValue(value).toPrecision(5)))
            }
            RowLayout {
                visible: quickPopup.kind.type==="number"
                TextField {
                    id: quickValue
                    Layout.fillWidth: true
                    text: String(quickPopup.current ?? "")
                    inputMethodHints: Qt.ImhFormattedNumbersOnly
                    onAccepted: if (quickApply.enabled) quickPopup.choose(quickPopup.parameter.integer ? Math.round(Number(text)) : Number(text))
                }
                Button {
                    id: quickApply
                    text: "Apply"
                    enabled: Number.isFinite(Number(quickValue.text)) && Number(quickValue.text)>=quickPopup.kind.min && Number(quickValue.text)<=quickPopup.kind.max
                    onClicked: quickPopup.choose(quickPopup.parameter.integer ? Math.round(Number(quickValue.text)) : Number(quickValue.text))
                }
            }
        }
    }
    Dialog {
        id: contextDialog
        property var sections: []
        modal: true
        anchors.centerIn: parent
        title: "Canvas actions"
        width: Math.min(root.width - 24, 360)
        standardButtons: Dialog.Close
        onClosed: canvas.forceActiveFocus()
        contentItem: ColumnLayout {
            Repeater {
                model: contextDialog.sections
                delegate: ColumnLayout {
                    id: section
                    required property var modelData
                    Label { text: section.modelData.menu.title; font.bold: true }
                    Repeater {
                        model: section.modelData.menu.choices
                        delegate: Button {
                            required property var modelData
                            Layout.fillWidth: true
                            text: modelData.label
                            onClicked: { contextDialog.close(); canvas.action(section.modelData.tool,modelData.input); canvas.forceActiveFocus() }
                        }
                    }
                }
            }
        }
    }
    Dialog {
        id: inputSettings
        property var draft: []
        anchors.centerIn: parent
        width: Math.min(root.width-16,720)
        height: Math.min(root.height-24,640)
        modal: true
        title: "Input bindings"
        standardButtons: Dialog.Cancel
        onClosed: canvas.forceActiveFocus()
        contentItem: ColumnLayout {
            Label { Layout.fillWidth: true; wrapMode: Text.WordWrap; text: "Use + to combine signals, e.g. key.space or mod.ctrl+key.z. Device scope is optional. Higher priority wins. Hold bindings select a tool for the next gesture only." }
            ListView {
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                spacing: 8
                model: inputSettings.draft.length
                delegate: ColumnLayout {
                    id: bindingRow
                    required property int index
                    property var rule: inputSettings.draft[index]
                    width: ListView.view.width
                    RowLayout {
                        Layout.fillWidth: true
                        TextField { Layout.fillWidth: true; text: bindingRow.rule.chord.join("+"); placeholderText: "Chord"; onTextEdited: bindingRow.rule.chord=text.split("+").map(s=>s.trim()).filter(s=>s.length) }
                        ComboBox {
                            model: ["hold","select","toggle","action"]
                            currentIndex: model.indexOf(bindingRow.rule.mode)
                            onActivated: bindingRow.rule.mode=currentText
                        }
                        ToolButton { text: "Remove"; onClicked: { let d=inputSettings.draft.slice(); d.splice(bindingRow.index,1); inputSettings.draft=d } }
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        TextField { Layout.fillWidth: true; text: bindingRow.rule.target; placeholderText: "Target ID"; onTextEdited: bindingRow.rule.target=text }
                        TextField { Layout.preferredWidth: 120; text: (bindingRow.rule.devices || []).join(","); placeholderText: "Devices"; onTextEdited: bindingRow.rule.devices=text.split(",").map(s=>s.trim()).filter(s=>s.length) }
                        SpinBox { from: -1000; to: 1000; value: bindingRow.rule.priority || 0; onValueModified: bindingRow.rule.priority=value }
                    }
                    TextField { Layout.fillWidth: true; text: (bindingRow.rule.tools || []).join(","); placeholderText: "Active tool scopes (optional, comma-separated IDs)"; onTextEdited: bindingRow.rule.tools=text.split(",").map(s=>s.trim()).filter(s=>s.length) }
                    CheckBox { text: "Exact modifiers"; checked: !!bindingRow.rule.exact_modifiers; onToggled: bindingRow.rule.exact_modifiers=checked }
                    MenuSeparator { Layout.fillWidth: true }
                }
            }
            RowLayout {
                Button { text: "Add"; onClicked: inputSettings.draft=inputSettings.draft.concat([{chord:["key.space"],devices:["mouse","pen"],mode:"hold",target:canvas.tool,input:null,priority:0,exact_modifiers:true,allow_during_gesture:false}]) }
                Button { text: "Defaults"; onClicked: inputSettings.draft=JSON.parse(JSON.stringify(canvas.defaultBindings())) }
                Item { Layout.fillWidth: true }
                Button { text: "Apply"; highlighted: true; onClicked: { if(canvas.setBindings(inputSettings.draft)) inputSettings.close() } }
            }
        }
    }
    Dialog {
        id: rowAction
        property var pending: ({})
        function openAction(action) {
            if (action.text || action.confirm) {
                pending = action
                actionText.text = action.text ? action.text.initial || "" : ""
                open()
            } else settings.applyAction(action)
        }
        anchors.centerIn: parent
        modal: true
        title: pending.label || "Confirm"
        standardButtons: Dialog.Ok | Dialog.Cancel
        ColumnLayout {
            Label { visible: !!rowAction.pending.confirm; text: rowAction.pending.confirm || "" }
            TextField { id: actionText; visible: !!rowAction.pending.text; Layout.fillWidth: true }
        }
        onClosed: if (!settings.opened) canvas.forceActiveFocus()
        onAccepted: {
            let action = Object.assign({}, pending)
            if (pending.text) {
                action.input = Object.assign({}, pending.input)
                action.input[pending.text.key] = actionText.text
            }
            settings.applyAction(action)
        }
    }
    Dialog {
        id: settings
        onClosed: canvas.forceActiveFocus()
        property string toolId
        property var menuData: ({})
        function applyParameter(key, value) {
            let values = Object.assign({}, menuData.panel.values)
            values[key] = value
            if (canvas.action(toolId, {settings: values}))
                menuData = canvas.menu(toolId)
        }
        function applyAction(action) {
            if (canvas.action(toolId, action.input))
                menuData = canvas.menu(toolId)
        }
        modal: true
        anchors.centerIn: parent
        width: Math.min(root.width-24, 440)
        title: menuData.title || "Tool settings"
        standardButtons: Dialog.Close
        ScrollView {
            anchors.fill: parent
            implicitHeight: Math.min(420, settingsBody.implicitHeight)
            ColumnLayout {
                id: settingsBody
                width: settings.width-36
                Repeater {
                    model: settings.menuData.choices || []
                    delegate: Button {
                        required property var modelData
                        Layout.fillWidth: true
                        text: modelData.label
                        onClicked: {
                            canvas.action(settings.toolId, modelData.input)
                            settings.menuData = canvas.menu(settings.toolId)
                        }
                    }
                }
                Repeater {
                    model: settings.menuData.panel ? settings.menuData.panel.parameters : []
                    delegate: ColumnLayout {
                        id: parameter
                        required property var modelData
                        property var value: settings.menuData.panel.values[modelData.key]
                        property var kind: modelData.kind
                        Layout.fillWidth: true
                        Label { text: parameter.modelData.label; Layout.fillWidth: true }
                        ComboBox {
                            Layout.fillWidth: true
                            visible: parameter.kind.type === "choice"
                            model: visible ? parameter.kind.choices.map(c => c[0]) : []
                            currentIndex: {
                                if (!visible) return -1
                                return parameter.kind.choices.findIndex(c => JSON.stringify(c[1]) === JSON.stringify(parameter.value))
                            }
                            onActivated: settings.applyParameter(parameter.modelData.key, parameter.kind.choices[currentIndex][1])
                        }
                        RowLayout {
                            visible: parameter.kind.type === "number"
                            Layout.fillWidth: true
                            Slider {
                                id: numeric
                                Layout.fillWidth: true
                                from: parameter.kind.min ?? 0
                                to: parameter.kind.max ?? 1
                                stepSize: parameter.modelData.integer ? 1 : 0
                                value: Number(parameter.value) || 0
                                onMoved: numericField.text = value.toFixed(parameter.modelData.integer ? 0 : 3)
                                onPressedChanged: if (!pressed && visible && Math.abs(value - Number(parameter.value)) > 0.000001)
                                    settings.applyParameter(parameter.modelData.key, value)
                            }
                            TextField {
                                id: numericField
                                Layout.preferredWidth: 92
                                text: Number(parameter.value).toString()
                                inputMethodHints: Qt.ImhFormattedNumbersOnly
                                onAccepted: {
                                    let v = Number(text)
                                    if (Number.isFinite(v) && v >= numeric.from && v <= numeric.to)
                                        settings.applyParameter(parameter.modelData.key, parameter.modelData.integer ? Math.round(v) : v)
                                }
                            }
                        }
                        RowLayout {
                            visible: parameter.kind.type === "color"
                            Layout.fillWidth: true
                            Rectangle {
                                width: 30; height: 30; radius: 4
                                color: visible && Array.isArray(parameter.value) ? Qt.rgb(parameter.value[0]/255, parameter.value[1]/255, parameter.value[2]/255) : "transparent"
                            }
                            TextField {
                                Layout.fillWidth: true
                                text: Array.isArray(parameter.value) ? "#" + parameter.value.map(v => Number(v).toString(16).padStart(2,"0")).join("") : ""
                                placeholderText: "#RRGGBB"
                                onAccepted: {
                                    if (/^#?[0-9a-fA-F]{6}$/.test(text)) {
                                        let v = text.replace("#","")
                                        settings.applyParameter(parameter.modelData.key, [parseInt(v.slice(0,2),16),parseInt(v.slice(2,4),16),parseInt(v.slice(4,6),16)])
                                    }
                                }
                            }
                        }
                    }
                }
                Repeater {
                    model: settings.menuData.rows_panel ? settings.menuData.rows_panel.actions : []
                    delegate: Button {
                        required property var modelData
                        Layout.fillWidth: true
                        text: modelData.label
                        enabled: modelData.enabled !== false
                        onClicked: rowAction.openAction(modelData)
                    }
                }
                Repeater {
                    model: settings.menuData.rows_panel ? settings.menuData.rows_panel.rows : []
                    delegate: ColumnLayout {
                        id: row
                        required property var modelData
                        required property int index
                        Layout.fillWidth: true
                        function reorderTo(target) {
                            let r=settings.menuData.rows_panel.reorder
                            let input=Object.assign({},r.input)
                            input[r.source_key]=row.modelData.key
                            input[r.target_key]=target.key
                            settings.applyAction({input:input})
                        }
                        RowLayout {
                            Layout.fillWidth: true
                            Button {
                                text: "↑"
                                visible: !!settings.menuData.rows_panel.reorder
                                enabled: row.index>0
                                Accessible.name: "Move up"
                                onClicked: row.reorderTo(settings.menuData.rows_panel.rows[row.index-1])
                            }
                            Button {
                                text: "↓"
                                visible: !!settings.menuData.rows_panel.reorder
                                enabled: row.index+1<settings.menuData.rows_panel.rows.length
                                Accessible.name: "Move down"
                                onClicked: row.reorderTo(settings.menuData.rows_panel.rows[row.index+1])
                            }
                        }
                        Button {
                            Layout.fillWidth: true
                            text: row.modelData.label
                            highlighted: !!row.modelData.selected
                            enabled: !!row.modelData.primary
                            onClicked: settings.applyAction({input: row.modelData.primary})
                        }
                        Flow {
                            Layout.fillWidth: true
                            spacing: 4
                            Repeater {
                                model: row.modelData.actions
                                delegate: Button {
                                    required property var modelData
                                    text: modelData.label
                                    enabled: modelData.enabled !== false
                                    highlighted: !!modelData.selected
                                    onClicked: rowAction.openAction(modelData)
                                }
                            }
                        }
                    }
                }
                Label {
                    visible: !!settings.menuData.rows_panel && !!settings.menuData.rows_panel.reorder
                    text: "Use the arrows to reorder rows."
                    wrapMode: Text.WordWrap
                    Layout.fillWidth: true
                }
            }
        }
    }
}
