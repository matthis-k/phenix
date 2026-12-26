import QtQuick
import qs.components

ShellTooltip {
    id: root

    required property Text label
    required property string plainText
    property Item viewport: label
    property bool clipped: label.truncated

    target: viewport
    detail: plainText
    requested: delay.ready && hover.hovered && clipped

    HoverHandler {
        id: hover
        parent: root.viewport
        enabled: root.clipped && root.plainText.length > 0
    }

    Timer {
        id: delay
        property bool ready: false
        interval: 450
        running: hover.hovered && root.clipped && !ready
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
