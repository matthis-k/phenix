import QtQuick
import QtQuick.Controls

// Native editing and IME live here; only the completed string goes into the
// document. The editor uses object-local geometry, exactly like canvas paint.
Item {
    id: host
    objectName: "canvasInlineEditor"
    required property Item surface
    required property color accent
    required property color panel
    property var prompt: null
    property var selectionPrompt: null
    property var cancelInput: null
    property string tool: ""
    property string error: ""
    property bool saving: false
    property real previewSize: NaN
    readonly property bool editing: prompt !== null
    readonly property bool previewing: !editing && selectionPrompt !== null && Number.isFinite(previewSize)
    readonly property var displayed: editing ? prompt : previewing ? selectionPrompt : null
    signal ended()
    visible: editing || previewing
    clip: true

    function begin(target, request, cancel) {
        if (editing || !cancel) return
        tool = target
        cancelInput = cancel
        error = ""
        prompt = request
        editor.text = request.initial
        editor.forceActiveFocus(Qt.MouseFocusReason)
        const caret = request.caret
        editor.cursorPosition = caret
            ? editor.positionAt(caret.x, caret.y)
            : editor.length
        Qt.inputMethod.show()
    }

    function finish(discard) {
        if (!editing || saving) return
        if (!discard && editor.inputMethodComposing) Qt.inputMethod.commit()
        const text = editor.text
        const unchanged = (!prompt.object && !text.trim().length) || text === prompt.initial
        const input = discard || unchanged ? cancelInput : Object.assign({}, prompt.input, {text: text})
        saving = true
        const result = surface.actionResult(tool, input)
        saving = false
        if (!result.ok) {
            error = result.error || qsTr("Could not save this text.")
            editor.forceActiveFocus()
            return
        }
        prompt = null
        previewSize = NaN
        cancelInput = null
        Qt.inputMethod.hide()
        ended()
    }

    FontLoader { id: handwriting; source: "qrc:/canvas/fonts/FuzzyBubbles-Regular.ttf" }

    // Consume this gesture rather than placing a second empty text box.
    MouseArea { enabled: host.editing; anchors.fill: parent; onClicked: host.finish(false) }
    TapHandler {
        enabled: host.editing
        acceptedDevices: PointerDevice.Stylus | PointerDevice.Airbrush | PointerDevice.TouchScreen
        gesturePolicy: TapHandler.ReleaseWithinBounds
        onTapped: point => {
            const local = frame.mapFromItem(host, point.position.x, point.position.y)
            if (!frame.contains(local)) host.finish(false)
            else if (!editor.inputMethodComposing)
                editor.cursorPosition = editor.positionAt(local.x, local.y)
        }
    }

    Item {
        id: frame
        width: host.displayed?.width || 1
        height: host.editing ? editor.height : sizeGhost.height
        // Compose document camera with the object's affine pose.
        transform: Matrix4x4 {
            matrix: {
                const c = host.surface.documentToItem
                const t = host.displayed?.transform
                if (!t || !c || c.length !== 6) return Qt.matrix4x4()
                return Qt.matrix4x4(
                    c[0]*t[0]+c[2]*t[1], c[0]*t[2]+c[2]*t[3], 0, c[0]*t[4]+c[2]*t[5]+c[4],
                    c[1]*t[0]+c[3]*t[1], c[1]*t[2]+c[3]*t[3], 0, c[1]*t[4]+c[3]*t[5]+c[5],
                    0, 0, 1, 0,
                    0, 0, 0, 1)
            }
        }
        Rectangle {
            anchors.fill: parent
            anchors.margins: -3
            color: "transparent"
            border.color: host.accent
            border.width: 1 / Math.max(0.01, host.surface.viewScale)
            radius: 3
        }

        Text {
            id: sizeGhost
            objectName: "canvasTextSizePreview"
            visible: host.previewing
            width: parent.width
            height: Math.max(font.pixelSize * 1.38, contentHeight + topPadding)
            font: editor.font
            topPadding: editor.topPadding
            color: editor.color
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
            text: host.previewing ? host.selectionPrompt.initial : ""
        }

        TextEdit {
            id: editor
            visible: host.editing
            objectName: "canvasInlineTextInput"
            width: parent.width
            height: Math.max(font.pixelSize * 1.38, contentHeight + topPadding)
            font.family: host.displayed?.font_family || handwriting.name
            font.pixelSize: Math.round(Number.isFinite(host.previewSize) ? host.previewSize : host.displayed?.size || 26)
            topPadding: Math.max(0, font.pixelSize - metrics.ascent)
            color: {
                const rgb = host.displayed?.color || [0, 0, 0]
                return Qt.rgba(rgb[0]/255, rgb[1]/255, rgb[2]/255, 1)
            }
            selectionColor: host.accent
            selectedTextColor: host.panel
            wrapMode: TextEdit.Wrap
            textFormat: TextEdit.PlainText
            selectByMouse: true
            Accessible.name: qsTr("Edit text on canvas")
            FontMetrics { id: metrics; font: editor.font }
            Keys.onPressed: event => {
                if (event.key === Qt.Key_Escape && !editor.inputMethodComposing) {
                    host.finish(true)
                    event.accepted = true
                } else if ((event.key === Qt.Key_Return || event.key === Qt.Key_Enter)
                          && (event.modifiers & Qt.ControlModifier)) {
                    host.finish(false)
                    event.accepted = true
                }
            }
        }
    }

    Label {
        objectName: "canvasInlineTextError"
        visible: !!host.error
        text: host.error
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: parent.bottom
        anchors.bottomMargin: 20
        padding: 10
        background: Rectangle { radius: 8; color: host.panel; border.color: host.accent }
    }
}
