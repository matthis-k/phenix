import QtQuick
import qs.components

ShellTooltip {
    id: root

    required property Text label
    required property string plainText

    target: label
    detail: plainText
    requested: delay.ready && hover.hovered && label.truncated

    HoverHandler {
        id: hover
        parent: root.label
        enabled: root.label.truncated && root.plainText.length > 0
    }

    Timer {
        id: delay
        property bool ready: false
        interval: 450
        running: hover.hovered && root.label.truncated && !ready
        onTriggered: ready = true
    }

    Connections {
        target: hover
        function onHoveredChanged() {
            if (!hover.hovered)
                delay.ready = false;
        }
    }

    onPlainTextChanged: delay.ready = false
}
