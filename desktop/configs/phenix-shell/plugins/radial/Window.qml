import QtQuick
import Quickshell
import Quickshell.Wayland
import qs.services
import Phenix.Style as Style

PanelWindow {
    id: root

    property var launcher: null
    property var dashboard: null
    property point anchorPoint: Qt.point(-1, -1)

    anchors.top: true
    anchors.bottom: true
    anchors.left: true
    anchors.right: true
    visible: false
    color: "transparent"
    focusable: true
    exclusionMode: ExclusionMode.Ignore
    WlrLayershell.layer: WlrLayer.Overlay
    WlrLayershell.keyboardFocus: WlrKeyboardFocus.Exclusive

    function open(x = -1, y = -1) {
        anchorPoint = Qt.point(x, y)
        visible = true
        radial.enter()
        radial.forceActiveFocus(Qt.ShortcutFocusReason)
    }

    function close() { visible = false }

    function hasPage(action) { return root.dashboard.dashboardTabs.includes(action.id) }

    MouseArea {
        anchors.fill: parent
        acceptedButtons: Qt.LeftButton | Qt.RightButton
        onClicked: mouse => {
            const p = radial.mapFromItem(parent, mouse.x, mouse.y)
            if (mouse.button === Qt.RightButton ||
                Math.hypot(p.x - radial.width / 2, p.y - radial.height / 2) > radial.rim)
                root.close()
        }
    }

    Style.RadialMenu {
        id: radial

        readonly property real margin: Style.PhenixConfig.layout.sectionInset
        readonly property var placement: Style.RadialGeometry.fitSquare(
            root.anchorPoint.x >= 0 && root.anchorPoint.y >= 0 ? root.anchorPoint
                : Qt.point(root.width / 2, root.height / 2),
            Qt.rect(margin, margin, Math.max(0, root.width - 2 * margin), Math.max(0, root.height - 2 * margin)),
            implicitWidth)
        x: placement.x
        y: placement.y
        width: placement.side
        height: width
        motion: Config.motion.palette
        // Offers what the shell has: the launcher, the dashboard and its pages can be absent.
        actions: (root.launcher ? [
            { id: "launcher", label: qsTr("App launcher") }
        ] : []).concat(root.dashboard ? [
            { id: "overview", label: qsTr("Quick settings") },
            { id: "devices", label: qsTr("Devices"), children: [
                { id: "wifi", label: qsTr("Network") },
                { id: "bluetooth", label: qsTr("Bluetooth") },
                { id: "audio", label: qsTr("Audio") }
            ].filter(root.hasPage) },
            { id: "notifications", label: qsTr("Notifications") }
        ].filter(action => action.children ? action.children.length > 0 : root.hasPage(action)) : [])
        onDismissed: root.close()
        onChosen: actionId => {
            root.close()
            Qt.callLater(() => {
                if (actionId === "launcher") root.launcher.open()
                else root.dashboard.openDashboard(actionId)
            })
        }
    }
}
