import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs as Native

Dialog {
    id: guard
    required property var editor
    required property var host
    property bool approved: false
    property bool copying: false
    objectName: "notebookCloseGuard"
    title: qsTr("Your notebook has unsaved changes")
    modal: true
    anchors.centerIn: parent
    width: Math.min(430, host.width - 24)
    closePolicy: Popup.NoAutoClose
    function allow(event) {
        if (approved || (!copying && editor.flushForClose())) return
        event.accepted = false
        if (!visible) open()
    }
    function finish() {
        approved = true
        editor.finishClose()
        guard.close()
        host.close()
    }
    contentItem: Column {
        spacing: 8
        Label { width: parent.width; wrapMode: Text.WordWrap; text: qsTr("The original file could not be saved. You can keep editing, retry, or save your work to a separate notebook.") }
        Button { width: parent.width; enabled: !guard.copying; objectName: "retryFailedClose"; text: qsTr("Retry save"); onClicked: if (guard.editor.flushForClose()) guard.finish() }
        Button {
            width: parent.width
            enabled: !guard.copying
            text: qsTr("Save a copy and close")
            onClicked: {
                if (Qt.platform.os === "android") guard.copying = guard.editor.chooseNotebookCopy(true)
                else destination.open()
            }
        }
        Button { width: parent.width; enabled: !guard.copying; objectName: "keepEditingAfterSaveFailure"; text: qsTr("Keep editing"); onClicked: guard.close() }
        Button { width: parent.width; enabled: !guard.copying; text: qsTr("Discard changes and close"); onClicked: guard.finish() }
    }
    Native.FileDialog {
        id: destination
        fileMode: Native.FileDialog.SaveFile
        title: qsTr("Save a recovery copy")
        defaultSuffix: "canvas"
        nameFilters: [qsTr("Canvas notebook (*.canvas)")]
        onAccepted: guard.copying = guard.editor.saveNotebookCopy(selectedFile, true)
    }
    Connections {
        target: guard.editor
        function onNotebookCopyFinished(ok, url) {
            if (!guard.copying) return
            guard.copying = false
            if (ok) guard.finish()
        }
    }
}
