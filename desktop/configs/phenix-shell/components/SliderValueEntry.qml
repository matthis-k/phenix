import QtQuick

Item {
    id: root
    required property var slider
    required property string displayText
    required property color ink
    property int fontSize: 12
    property bool editing: false
    signal valueEntered(real value)

    implicitHeight: slider.height
    Accessible.role: Accessible.Button
    Accessible.name: qsTr("Edit %1").arg(displayText)
    Accessible.onPressAction: beginEdit()
    activeFocusOnTab: enabled
    Keys.onReturnPressed: beginEdit()
    Keys.onSpacePressed: beginEdit()

    function beginEdit() {
        if (!enabled || editing) return;
        editor.text = Number(slider.value).toLocaleString(Qt.locale(), "f", 0);
        editing = true;
        editor.forceActiveFocus();
        editor.selectAll();
    }

    function finishEdit() {
        const input = editor.text.trim();
        let number = NaN;
        try {
            if (input.length) number = Number.fromLocaleString(Qt.locale(), input);
        } catch (_) {
            // Parsing failures are treated the same as a cancelled edit.
        }
        const low = Math.min(slider.from, slider.to);
        const high = Math.max(slider.from, slider.to);
        editing = false;
        if (Number.isFinite(number) && number >= low && number <= high && low !== high) {
            const next = slider.valueAt((number - slider.from) / (slider.to - slider.from));
            if (next !== slider.value)
                valueEntered(next);
        }
    }

    Text {
        anchors.fill: parent
        visible: !root.editing
        horizontalAlignment: Text.AlignRight
        verticalAlignment: Text.AlignVCenter
        text: root.displayText
        color: root.ink
        font.pixelSize: root.fontSize
        font.bold: true
        font.underline: root.activeFocus || mouse.containsMouse
    }

    MouseArea {
        id: mouse
        anchors.fill: parent
        enabled: !root.editing
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        onClicked: root.beginEdit()
    }

    TextInput {
        id: editor
        objectName: "exactSliderValue"
        anchors.fill: parent
        visible: root.editing
        clip: true
        horizontalAlignment: Text.AlignRight
        verticalAlignment: Text.AlignVCenter
        color: root.ink
        font.pixelSize: root.fontSize
        font.bold: true
        selectByMouse: true
        inputMethodHints: Qt.ImhFormattedNumbersOnly
        Accessible.name: qsTr("Exact slider value")
        Keys.onReturnPressed: event => {
            event.accepted = true;
            root.finishEdit();
            root.forceActiveFocus();
        }
        Keys.onEnterPressed: event => {
            event.accepted = true;
            root.finishEdit();
            root.forceActiveFocus();
        }
        onActiveFocusChanged: if (!activeFocus) root.editing = false
        Keys.onEscapePressed: event => {
            root.editing = false;
            root.forceActiveFocus();
            event.accepted = true;
        }
    }
}
