import QtQuick

Item {
    id: root

    property bool open: false
    property bool hovered: false
    property bool pressed: false
    property bool keyboardFocus: false
    property string indicatorStyle: "underline"
    property bool leadingEdge: false
    property bool trailingEdge: false
    property real stripRadius: 0
    property real markerRadius: 0
    property bool joinsPanel: false
    property int inset: 4
    property color accent
    property color focusColor
    property color hoverFill
    property color pressFill
    readonly property bool terminal: indicatorStyle === "terminal"
    readonly property real fillRadius: Math.max(0, Math.min(root.stripRadius, root.width / 2, root.height / 2))

    Rectangle {
        objectName: "statusCellFill"
        anchors.fill: parent
        color: {
            if (root.pressed)
                return root.pressFill;
            if (root.open)
                return Qt.rgba(root.accent.r, root.accent.g, root.accent.b,
                    root.indicatorStyle === "cell" ? 0.30 : 0.12);
            return root.hovered ? root.hoverFill : "transparent";
        }
        topLeftRadius: root.leadingEdge ? root.fillRadius : 0
        bottomLeftRadius: topLeftRadius
        topRightRadius: root.trailingEdge ? root.fillRadius : 0
        bottomRightRadius: topRightRadius
    }

    Rectangle {
        objectName: "statusCellIndicator"
        visible: root.open && root.indicatorStyle !== "cell"
        color: root.accent
        height: root.terminal ? 2 : 3
        radius: Math.max(0, Math.min(root.markerRadius, width / 2, height / 2))
        anchors.horizontalCenter: parent.horizontalCenter
        width: Math.max(0, root.terminal ? root.width - root.inset * 2 : Math.min(32, root.width - root.inset * 2))
        y: root.terminal ? 0 : parent.height - height - root.inset
    }

    Rectangle {
        visible: root.keyboardFocus
        anchors.fill: parent
        anchors.margins: Math.max(2, root.inset / 2)
        color: "transparent"
        border.width: 1
        border.color: root.focusColor
    }
}
