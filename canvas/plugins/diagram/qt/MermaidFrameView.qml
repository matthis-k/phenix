pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Phenix.Canvas

Item {
    id: view
    objectName: "mermaidFrame"
    required property var frame
    required property var services
    required property var loadDraft
    required property var storeDraft
    required property color surfaceColor
    required property color textColor
    readonly property string committed: frame?.payload?.source || ""
    readonly property bool editable: !!frame && frame.editable === true
    readonly property real header: Math.min(height - 1, height * 38 / Math.max(38, frame?.rect?.[3] || 38))
    property bool sourceMode: false
    property bool editMode: false
    readonly property var targets: editMode && !sourceMode && frame?.payload
        ? MermaidClipboard.targets(frame.payload) : []
    readonly property real sx: width / Math.max(1,frame?.rect?.[2] || 1)
    readonly property real sy: height / Math.max(1,frame?.rect?.[3] || 1)
    function openLabel(node) {
        labelEdit.node = node.index
        labelEdit.revision = committed
        labelField.text = node.label
        labelEdit.open()
        labelField.forceActiveFocus()
        labelField.selectAll()
    }
    property string draft: ""
    property string base: ""
    property string errorText: ""
    readonly property bool dirty: draft !== base
    readonly property bool conflicted: base !== committed && dirty

    function resetDraft() {
        base = committed; draft = committed; errorText = ""
        if (frame) storeDraft(frame,null)
    }
    function updateDraft(text) {
        draft = text
        // Editing back to the baseline clears the pending draft. If the
        // source changed elsewhere meanwhile, reveal the committed version.
        if (draft === base || draft === committed) resetDraft()
        else storeDraft(frame,{base,draft})
    }
    Component.onCompleted: {
        const pending = frame ? loadDraft(frame) : null
        if (pending && pending.draft !== committed) {
            base = pending.base
            draft = pending.draft
            sourceMode = true
        } else resetDraft()
    }
    onCommittedChanged: Qt.callLater(reconcileSource)
    function reconcileSource() {
        // Frame rows are replaced during document invalidation. Do not write
        // draft state while bindings are still evaluating that replacement.
        if (draft === base || draft === committed) resetDraft()
    }
    function submit() {
        const result = services.actionResult("phenix.diagram.edit",{action:"frame_update",id:frame.id,source:draft})
        if (result?.ok) resetDraft()
        else errorText = result?.error || qsTr("Unable to update diagram")
    }
    function interceptsCanvasInput(scenePoint) {
        if (!visible || !enabled) return false
        const p = mapFromItem(null,scenePoint.x,scenePoint.y)
        if (p.x < 9 || p.x > width - 9 || p.y < 3 || p.y > height-10) return false
        return (sourceMode && p.y >= header) || tabs.contains(tabs.mapFromItem(view,p.x,p.y)) ||
            targets.some(n => p.x>=n.rect[0]*sx && p.x<=(n.rect[0]+n.rect[2])*sx &&
                               p.y>=n.rect[1]*sy && p.y<=(n.rect[1]+n.rect[3])*sy)
    }
    Rectangle {
        x: 1; y: 1; width: view.width-2; height: Math.max(0,view.header-1)
        color: view.surfaceColor
    }
    Label {
        x: 10; width: Math.max(0,tabs.x-x-5)
        y: Math.max(0,(view.header-height)/2)
        visible: width > 55
        text: qsTr("Mermaid"); elide: Text.ElideRight
        color: view.textColor; font.pixelSize: Math.min(15,Math.max(9,view.header*0.42))
    }
    Row {
        id: tabs
        anchors.right: parent.right; anchors.rightMargin: 9
        y: 3; spacing: 2
        height: Math.max(0,view.header-5)
        ToolButton {
            objectName: "mermaidFrameDiagramTab"
            width: Math.min(80,(view.width-25)/3); height: tabs.height
            text: qsTr("Diagram"); font.bold: !view.sourceMode
            font.pixelSize: Math.min(14,Math.max(9,tabs.height*0.42))
            onClicked: {view.sourceMode = false; view.editMode = false}
        }
        ToolButton {
            objectName: "mermaidFrameSourceTab"
            width: Math.min(80,(view.width-25)/3); height: tabs.height
            text: qsTr("Source"); font.bold: view.sourceMode
            font.pixelSize: Math.min(14,Math.max(9,tabs.height*0.42))
            onClicked: view.sourceMode = true
        }
        ToolButton {
            objectName: "mermaidFrameEditLabels"
            visible: !view.sourceMode && view.editable
            width: Math.min(80,(view.width-25)/3); height: tabs.height
            text: view.editMode ? qsTr("Done") : qsTr("Edit labels")
            font.pixelSize: Math.min(13,Math.max(9,tabs.height*0.42))
            onClicked: view.editMode = !view.editMode
        }
    }
    Repeater {
        model: view.targets
        delegate: ToolButton {
            required property var modelData
            required property int index
            objectName: "mermaidLabelTarget-" + index
            x: modelData.rect[0]*view.sx; y: modelData.rect[1]*view.sy
            width: modelData.rect[2]*view.sx; height: modelData.rect[3]*view.sy
            Accessible.name: qsTr("Edit %1").arg(modelData.label)
            background: Rectangle {
                radius: 5; color: "transparent"; border.color: "#426082"; border.width: 1
            }
            onClicked: view.openLabel(modelData)
        }
    }
    Dialog {
        id: labelEdit
        objectName: "mermaidLabelEdit"
        property int node: -1
        property string revision
        anchors.centerIn: parent
        width: Math.min(320,view.width)
        modal: true
        title: qsTr("Edit node label")
        onClosed: labelError.text = ""
        contentItem: ColumnLayout {
            Label {Layout.fillWidth:true; wrapMode:Text.WordWrap; text:qsTr("Visual edits update the Mermaid source and normalize its formatting.")}
            TextField {id: labelField; objectName:"mermaidNodeLabel"; Layout.fillWidth:true; maximumLength:256;
                Accessible.name:qsTr("Node label"); onAccepted: commitLabel.click()}
            Label {id:labelError; Layout.fillWidth:true; visible:text!==""; wrapMode:Text.WordWrap}
            RowLayout {
                Item {Layout.fillWidth:true}
                Button {text:qsTr("Cancel"); onClicked:labelEdit.close()}
                Button {
                    id: commitLabel; objectName:"mermaidLabelApply"; text:qsTr("Apply")
                    onClicked: {
                        if (labelEdit.revision !== view.committed) {labelError.text = qsTr("The diagram changed. Reopen this edit."); return}
                        const result = view.services.actionResult("phenix.diagram.edit",{action:"frame_label",id:view.frame.id,node:labelEdit.node,label:labelField.text})
                        if (result?.ok) labelEdit.close()
                        else labelError.text = result?.error || qsTr("Unable to edit label")
                    }
                }
            }
        }
    }
    Rectangle {
        visible: view.sourceMode
        x: 1; y: view.header; width: view.width-2; height: view.height-y-1
        color: view.surfaceColor; clip: true
        ColumnLayout {
            anchors.fill: parent; anchors.margins: 7; spacing: 4
            ScrollView {
                Layout.fillWidth: true; Layout.fillHeight: true; clip: true
                TextArea {
                    objectName: "mermaidFrameSource"
                    text: view.draft; color: view.textColor
                    font.family: "monospace"; font.pixelSize: 13
                    readOnly: !view.editable; wrapMode: TextEdit.NoWrap
                    textFormat: TextEdit.PlainText
                    Accessible.name: qsTr("Mermaid source")
                    onTextChanged: if (activeFocus && text !== view.draft) view.updateDraft(text)
                }
            }
            Label {
                objectName: "mermaidFrameError"
                Layout.fillWidth: true; visible: view.errorText !== "" || view.conflicted
                text: view.conflicted ? qsTr("Saved source changed. Reload before applying.") : view.errorText
                color: view.textColor; wrapMode: Text.WordWrap
                Accessible.name: text
            }
            RowLayout {
                Layout.fillWidth: true
                ToolButton {
                    text: qsTr("Reload"); visible: view.dirty || view.conflicted
                    onClicked: view.resetDraft()
                }
                Item { Layout.fillWidth: true }
                ToolButton {
                    objectName: "mermaidFrameDetach"; text: qsTr("Detach copy")
                    enabled: view.editable && !view.dirty
                    onClicked: {
                        const result = view.services.actionResult("phenix.diagram.edit",{action:"frame_detach",id:view.frame.id})
                        view.errorText = result?.ok ? "" : (result?.error || qsTr("Unable to detach diagram"))
                        if (result?.ok) view.sourceMode = false
                    }
                }
                Button {
                    objectName: "mermaidFrameApply"; text: qsTr("Apply")
                    enabled: view.editable && view.dirty && !view.conflicted
                    onClicked: view.submit()
                }
            }
        }
    }
}
