import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Dialogs
import Phenix.Canvas 1.0

ApplicationWindow {
    id: root
    width: 1100
    height: 760
    visible: true
    title: "Phenix Canvas"
    CanvasSurface {
        id: canvas
        objectName: "canvasSurface"
        anchors.top: dock.bottom
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
    }
    header: ToolBar {
        RowLayout {
            anchors.fill: parent
            ToolButton { text: "Open"; onClicked: openDialog.open() }
            ToolButton { text: "Save"; onClicked: canvas.save() }
            ToolButton { text: "Undo"; onClicked: canvas.undo() }
            ToolButton { text: "Redo"; onClicked: canvas.redo() }
            Item { Layout.fillWidth: true }
            Label { text: canvas.error; color: "#b91c1c"; elide: Text.ElideRight; Layout.maximumWidth: 300 }
        }
    }
    FileDialog {
        id: openDialog
        nameFilters: ["Canvas documents (*.canvas)"]
        onAccepted: canvas.open(selectedFile)
    }
    ColumnLayout {
        id: dock
        anchors.top: parent.top
        anchors.left: parent.left
        anchors.right: parent.right
        spacing: 2
        ScrollView {
            Layout.fillWidth: true
            Layout.preferredHeight: 54
            ScrollBar.vertical.policy: ScrollBar.AlwaysOff
            Row {
                spacing: 4
                Repeater {
                    model: canvas.tools
                    delegate: ToolButton {
                        required property var modelData
                        text: modelData.label
                        checked: canvas.tool === modelData.id
                        checkable: modelData.gesture
                        onClicked: {
                            if (modelData.menu && (!modelData.gesture || canvas.tool === modelData.id)) {
                                settings.toolId = modelData.id
                                settings.data = canvas.menu(modelData.id)
                                settings.open()
                            } else canvas.activate(modelData.id)
                        }
                    }
                }
            }
        }
        RowLayout {
            visible: !!canvas.interaction.hint || !!canvas.interaction.pending
            Layout.fillWidth: true
            Label { text: canvas.interaction.hint || ""; Layout.fillWidth: true; wrapMode: Text.WordWrap }
            Button { text: "Back"; visible: !!canvas.interaction.back; onClicked: canvas.action(canvas.tool, canvas.interaction.back) }
            Button { text: "Confirm"; visible: !!canvas.interaction.confirm; onClicked: canvas.action(canvas.tool, canvas.interaction.confirm) }
            Button { text: "Cancel"; visible: !!canvas.interaction.cancel; onClicked: canvas.action(canvas.tool, canvas.interaction.cancel) }
        }
    }
    Dialog {
        id: settings
        property string toolId
        property var data: ({})
        modal: true
        anchors.centerIn: parent
        width: Math.min(root.width-24, 440)
        title: data.title || "Tool settings"
        standardButtons: Dialog.Close
        ScrollView {
            anchors.fill: parent
            implicitHeight: Math.min(420, settingsBody.implicitHeight)
            ColumnLayout {
                id: settingsBody
                width: settings.width-36
                Repeater {
                    model: settings.data.choices || []
                    delegate: Button {
                        required property var modelData
                        Layout.fillWidth: true
                        text: modelData.label
                        onClicked: {
                            canvas.action(settings.toolId, modelData.input)
                            settings.data = canvas.menu(settings.toolId)
                        }
                    }
                }
                Label {
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    visible: !!settings.data.panel || !!settings.data.rows_panel
                    text: "Structured settings and row panels are not yet ported."
                }
            }
        }
    }
}
