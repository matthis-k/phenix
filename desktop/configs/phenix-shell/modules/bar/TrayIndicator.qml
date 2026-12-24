import QtQuick
import Quickshell
import Quickshell.Services.SystemTray as Sni
import qs.components
import qs.services
import Phenix.Ui as Ui

Item {
    id: root

    required property var screenState
    property int availableWidth: 360
    readonly property var trayItems: Sni.SystemTray.items.values
    readonly property int attentionCount: trayItems.filter(item => item.status === Sni.Status.NeedsAttention).length
    property bool nativeActions: Quickshell.env("PHENIX_TRAY_NATIVE_ACTIONS") === "1"
    property bool expanded: false
    property Item selectedButton: null
    property var selectedApp: null
    property bool dragInProgress: false
    property real dragDistance: 0
    property bool joinsLeft: false
    property bool joinsRight: false
    readonly property real surfaceRadius: Math.min(Config.spacing.unit, Config.styling.shapeRadius)

    // The full compact cell remains interactive; never steal neighboring status hits.
    readonly property int minimumGripWidth: grip.markerExtent
    readonly property int gripWidth: availableWidth >= grip.compactExtent
        ? grip.compactExtent : minimumGripWidth
    readonly property int dividerWidth: 1
    readonly property real maximumReveal: Math.max(0, Math.min(apps.width, availableWidth - gripWidth - dividerWidth))
    property real reveal: dragInProgress
        ? Math.max(0, Math.min(maximumReveal, (expanded ? maximumReveal : 0) - dragDistance))
        : expanded ? maximumReveal : 0

    Behavior on reveal {
        enabled: !root.dragInProgress
        NumberAnimation { duration: Config.motion.micro; easing.type: Easing.OutCubic }
    }

    objectName: "inlineTray"
    visible: trayItems.length > 0 && availableWidth >= gripWidth
    implicitWidth: gripWidth + reveal + dividerWidth

    function closeMenu() {
        selectedButton = null;
        selectedApp = null;
        menu.resetMenu();
    }

    function openMenu(button, app) {
        if (!app.hasMenu || !app.menu)
            return;
        if (selectedButton === button) {
            closeMenu();
            return;
        }
        if (screenState?.dashboardOpen)
            screenState.closeDashboard();
        selectedApp = app;
        selectedButton = button;
        menu.openMenu(app.menu, app.title || app.tooltipTitle || app.id || qsTr("App menu"));
    }

    onExpandedChanged: if (!expanded) closeMenu()
    onTrayItemsChanged: {
        if (!trayItems.length) expanded = false;
        if (selectedApp && !trayItems.includes(selectedApp)) closeMenu();
    }

    Connections {
        target: root.selectedApp
        ignoreUnknownSignals: true
        function onMenuChanged() { root.closeMenu(); }
        function onHasMenuChanged() { if (!root.selectedApp?.hasMenu) root.closeMenu(); }
    }

    Connections {
        target: root.screenState
        ignoreUnknownSignals: true
        function onDashboardPhaseChanged() {
            if (root.screenState.dashboardPhase === "opening" || root.screenState.dashboardPhase === "switching")
                root.closeMenu();
        }
    }

    // The tray extends the same bar surface, rather than floating next to it.
    JoinedSurface {
        objectName: "traySurface"
        anchors.fill: parent
        color: Config.controlTones.control
        radius: root.surfaceRadius
        joinsLeft: root.joinsLeft
        joinsRight: root.joinsRight
    }

    Rectangle {
        objectName: "trayStatusSeparator"
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        width: root.dividerWidth
        height: grip.markerHeight
        radius: width / 2
        color: grip.surfaceColor
    }

    Flickable {
        id: items
        anchors.right: parent.right
        anchors.rightMargin: root.dividerWidth
        anchors.verticalCenter: parent.verticalCenter
        width: root.reveal
        height: parent.height
        visible: width > 0
        // Reveal from the status-bar seam without reflowing the icons.
        contentX: Math.max(0, contentWidth - width)
        contentWidth: apps.width
        contentHeight: height
        interactive: root.expanded && !root.dragInProgress && contentWidth > width
        boundsBehavior: Flickable.StopAtBounds
        flickableDirection: Flickable.HorizontalFlick
        clip: true
        onContentXChanged: if (root.selectedButton) root.closeMenu()

        // Keep scrolling the tray itself in menu-only mode. Native mode forwards the wheel over an item.
        WheelHandler {
            enabled: items.interactive && !root.nativeActions
            orientation: Qt.Vertical
            onWheel: event => {
                const delta = event.pixelDelta.y || event.angleDelta.y / 3;
                items.contentX = Math.max(0, Math.min(items.contentWidth - items.width, items.contentX - delta));
            }
        }

        Row {
            id: apps
            height: items.height

            Repeater {
                model: root.trayItems

                delegate: ActionButton {
                    id: button
                    required property var modelData
                    readonly property bool hasMenu: modelData.hasMenu && !!modelData.menu

                    readonly property bool canActivate: root.nativeActions && !modelData.onlyMenu
                    readonly property bool ready: root.expanded && !root.dragInProgress

                    component AppWheel: WheelHandler {
                        enabled: root.nativeActions && button.ready
                        onWheel: event => {
                            const horizontal = orientation === Qt.Horizontal;
                            const axis = horizontal ? "x" : "y";
                            const delta = event.angleDelta[axis] || event.pixelDelta[axis];
                            if (delta) button.modelData.scroll(Math.round(delta), horizontal);
                        }
                    }

                    objectName: "trayApp:" + modelData.id
                    width: apps.height
                    height: apps.height
                    active: root.selectedButton === button
                    backgroundColor: "transparent"
                    hoverEnabled: !root.dragInProgress
                    accentColor: Config.styling.text1
                    indicatorOnHover: false
                    activeFocusOnTab: (hasMenu || canActivate) && ready
                    cursorShape: hasMenu || canActivate ? Qt.PointingHandCursor : Qt.ArrowCursor
                    accessibleName: modelData.title || modelData.tooltipTitle || modelData.id || qsTr("Background app")
                    accessibleDescription: canActivate ? qsTr("Activate app") : hasMenu ? qsTr("Open app menu") : qsTr("No menu")
                    toolTipTitle: accessibleName
                    toolTipText: modelData.tooltipDescription || accessibleDescription
                    toolTipAbovePanel: true
                    onClicked: {
                        if (!ready) return;
                        if (canActivate) modelData.activate();
                        else if (hasMenu) root.openMenu(button, modelData);
                    }

                    TapHandler {
                        enabled: root.nativeActions && button.ready && !button.modelData.onlyMenu
                        acceptedButtons: Qt.MiddleButton
                        onTapped: button.modelData.secondaryActivate()
                    }
                    AppWheel { orientation: Qt.Vertical }
                    AppWheel { orientation: Qt.Horizontal }

                    TapHandler {
                        enabled: button.hasMenu && button.ready
                        acceptedButtons: Qt.RightButton
                        onTapped: root.openMenu(button, button.modelData)
                    }

                    contentItem: Item {
                        Icon {
                            anchors.centerIn: parent
                            iconName: "application-x-executable-symbolic"
                            useBuiltInGlyph: false
                            source: button.modelData.icon || undefined
                            monochrome: !button.modelData.icon
                                || /-symbolic(?:\.[a-z]+)?(?:[?#].*)?$/i.test(String(button.modelData.icon))
                            color: monochrome ? Config.styling.text0 : null
                            implicitSize: Math.min(20, button.height * 0.62)
                        }

                        Badge {
                            anchors.top: parent.top
                            anchors.right: parent.right
                            anchors.margins: Config.spacing.xxs
                            text: button.modelData.status === Sni.Status.NeedsAttention ? "!" : ""
                            badgeColor: Config.styling.warning
                        }
                    }
                }
            }
        }
    }

    InteractiveButton {
        id: toggle
        anchors.left: parent.left
        anchors.verticalCenter: parent.verticalCenter
        width: root.gripWidth
        height: parent.height
        objectName: "systemTrayToggle"
        padding: 0
        horizontalPadding: 0
        verticalPadding: 0
        cursorShape: Qt.SplitHCursor
        accessibleName: root.expanded ? qsTr("Collapse system tray") : qsTr("Expand system tray")
        accessibleDescription: root.expanded ? qsTr("Drag right or activate to collapse") : qsTr("Drag left or activate to expand")
        toolTipTitle: accessibleName
        toolTipText: !root.expanded && root.attentionCount
            ? accessibleDescription + " · " + qsTr("%n app(s) need attention", "", root.attentionCount)
            : accessibleDescription
        toolTipAbovePanel: true
        onClicked: root.expanded = !root.expanded
        Keys.onLeftPressed: event => { event.accepted = true; root.expanded = true; }
        Keys.onRightPressed: event => { event.accepted = true; root.expanded = false; }

        scaleTarget: null

        contentItem: Ui.EdgeDragHandle {
            id: grip
            visualObjectName: "trayDragGrip"
            direction: root.expanded ? Qt.RightArrow : Qt.LeftArrow
            edgeAlignment: Qt.AlignLeft
            surfaceColor: Config.styling.bg4
            indicatorColor: Config.styling.primaryAccent
            activeColor: Config.styling.text0
            highlighted: toggle.hovered || toggle.visualFocus
            dragging: trayDrag.dragging

            Rectangle {
                anchors.top: parent.top
                anchors.right: parent.right
                anchors.margins: Config.spacing.xxs
                width: 5
                height: width
                radius: width / 2
                visible: root.reveal === 0 && root.attentionCount > 0
                color: Config.styling.warning
            }
        }

        Ui.EdgeDragHandler {
            id: trayDrag
            onDragStarted: (dx, dy) => {
                root.dragDistance = dx;
                root.dragInProgress = true;
                root.closeMenu();
            }
            onDragMoved: (dx, dy) => {
                if (root.dragInProgress) root.dragDistance = dx;
            }
            onDragFinished: (dx, dy, committed) => {
                if (committed) {
                    const threshold = Config.spacing.xs * 2;
                    if (dx <= -threshold) root.expanded = true;
                    else if (dx >= threshold) root.expanded = false;
                }
                root.dragInProgress = false;
            }
        }
    }

    PopupWindow {
        id: popup

        visible: !!root.selectedButton && menu.visibleCount > 0
        color: "transparent"
        objectName: "trayPopup"
        // A mapped xdg_popup must not follow the changing menu stack size.
        // Reserve the available cascade envelope; only the visible stack takes input.
        implicitWidth: menu.popupWidth
        implicitHeight: Math.max(1, menu.maximumHeight)
        mask: Region { item: menu }
        anchor.item: root.Window.window?.contentItem ?? null
        anchor.rect.x: menu.popupAnchorX
        anchor.gravity: Edges.Bottom | Edges.Right
        anchor.rect.y: Math.max(0, (root.Window.window?.height ?? root.height) - 1)
        anchor.margins.top: -Config.spacing.xxs
        anchor.adjustment: PopupAdjustment.Slide
        grabFocus: true

        onVisibleChanged: if (!visible && root.selectedButton && menu.visibleCount) root.closeMenu()

        DbusMenuStack {
            id: menu
            width: implicitWidth
            height: implicitHeight
            x: direction < 0 ? parent.width - width : 0
            objectName: "trayPanel"
            menuOpen: !!root.selectedButton
            maximumWidth: root.Window.window?.width ?? 304
            anchorRight: {
                const item = root.selectedButton || toggle;
                // mapToItem does not track position changes of its inputs.
                const _ = [item.x, root.x, items.contentX, toggle.x];
                return item.mapToItem(null, item.width, 0).x;
            }
            // Use the bar's output before the popup maps, so the available height
            // remains stable for the whole menu session.
            maximumHeight: Math.max(1,
                (root.QsWindow.window?.screen?.height ?? popup.screen?.height ?? 0) - root.height - 16)
            onCloseRequested: root.closeMenu()
        }
    }
}
