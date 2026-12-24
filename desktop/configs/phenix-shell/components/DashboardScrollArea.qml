import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import qs.services

ScrollView {
    id: root

    property int contentSpacing: -1
    property bool compactContent: false
    property bool forwardHorizontalWheel: true
    property var tabSwipeTarget: null
    default property alias content: contentColumn.data

    function forwardTabSwipe(event) {
        return tabSwipeTarget && tabSwipeTarget.queueTabSwipeFromWheelEvent
            ? tabSwipeTarget.queueTabSwipeFromWheelEvent(event)
            : false;
    }

    clip: true
    contentWidth: availableWidth
    Layout.fillWidth: true
    ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
    ScrollBar.vertical.policy: scrollPolicy.canScroll ? ScrollBar.AsNeeded : ScrollBar.AlwaysOff

    readonly property OverflowScrollPolicy scrollPolicy: OverflowScrollPolicy {
        viewport: root.contentItem as Flickable
    }

    background: Rectangle {
        color: "transparent"
    }

    WheelHandler {
        enabled: root.forwardHorizontalWheel
        acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad
        orientation: Qt.Horizontal
        blocking: false
        target: null

        onWheel: event => event.accepted = root.forwardTabSwipe(event)
    }

    SemanticColumn {
        id: contentColumn
        width: root.availableWidth
        group: root.compactContent ? SemanticColumn.Compact : SemanticColumn.Content
        gapOverride: root.contentSpacing
    }
}
