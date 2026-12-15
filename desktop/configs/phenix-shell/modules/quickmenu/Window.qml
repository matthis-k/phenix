import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Quickshell
import Quickshell.Wayland

import qs.animations as Animations
import qs.services
import qs.components
import "../../services/domains" as Model

PanelWindow {
    id: root

    property var shellScreenState
    required property Model.FeatureSet features
    required property Model.DashboardMode dashboardMode
    required property Model.SessionState sessionState
    signal sessionOperationRequested(string operation)
    readonly property string presentationMode: root.dashboardMode.mode
    readonly property bool detailed: root.dashboardMode.detailed
    readonly property var dashboardTabs: root.dashboardMode.tabOrder
    readonly property bool dashboardVisible: !!shellScreenState
        && shellScreenState.dashboardPhase !== "closed"
    property real tabSwipeAccumulator: 0
    readonly property real tabSwipeThreshold: Config.spacing.xxl

    focusable: true

    function setPresentationMode(mode) {
        root.dashboardMode.setMode(mode);
    }

    function togglePresentationMode() {
        root.dashboardMode.toggle();
    }

    function tabIndex(tabName) {
        const index = root.dashboardTabs.indexOf(String(tabName || ""));
        return index >= 0 ? index : root.dashboardTabs.indexOf("overview");
    }

    function stepDashboardTab(offset) {
        if (!root.shellScreenState || !root.shellScreenState.dashboardOpen)
            return false;
        const currentIndex = root.tabIndex(root.shellScreenState.activeTab);
        const nextTab = root.dashboardTabs[currentIndex + offset];
        if (!nextTab)
            return false;
        root.shellScreenState.openDashboard(nextTab);
        return true;
    }

    function resetTabSwipe() {
        tabSwipeAccumulator = 0;
    }

    function queueTabSwipe(delta) {
        if (!shellScreenState || shellScreenState.dashboardPhase !== "open")
            return;

        tabSwipeAccumulator += delta;
        if (Math.abs(tabSwipeAccumulator) < tabSwipeThreshold)
            return;

        root.stepDashboardTab(tabSwipeAccumulator < 0 ? 1 : -1);
        resetTabSwipe();
    }

    function queueTabSwipeFromWheelEvent(event) {
        const delta = event.pixelDelta.x !== 0
            ? event.pixelDelta.x
            : event.angleDelta.x / 4;
        if (delta === 0)
            return false;

        queueTabSwipe(delta);
        return true;
    }

    function positionTabInstantly(targetIndex) {
        const contentView = selection.contentItem;
        const previousMoveDuration = contentView
            && contentView.highlightMoveDuration !== undefined
            ? contentView.highlightMoveDuration
            : undefined;
        const previousResizeDuration = contentView
            && contentView.highlightResizeDuration !== undefined
            ? contentView.highlightResizeDuration
            : undefined;

        if (previousMoveDuration !== undefined)
            contentView.highlightMoveDuration = 0;
        if (previousResizeDuration !== undefined)
            contentView.highlightResizeDuration = 0;

        selection.setCurrentIndex(targetIndex);
        if (contentView && contentView.positionViewAtIndex)
            contentView.positionViewAtIndex(targetIndex, ListView.Beginning);
        if (contentView
                && contentView.contentX !== undefined
                && selection.width > 0)
            contentView.contentX = targetIndex * selection.width;

        Qt.callLater(function() {
            if (!contentView)
                return;
            if (previousMoveDuration !== undefined)
                contentView.highlightMoveDuration = previousMoveDuration;
            if (previousResizeDuration !== undefined)
                contentView.highlightResizeDuration = previousResizeDuration;
        });
    }

    function syncCurrentTab(animate) {
        if (!shellScreenState)
            return;

        const targetIndex = root.tabIndex(shellScreenState.activeTab);
        const contentView = selection.contentItem;
        const expectedX = targetIndex * selection.width;
        const visuallyAligned = !contentView
            || contentView.contentX === undefined
            || Math.abs(contentView.contentX - expectedX) < 0.5;
        if (selection.currentIndex === targetIndex && visuallyAligned)
            return;

        if (animate === true) {
            selection.setCurrentIndex(targetIndex);
            return;
        }

        root.positionTabInstantly(targetIndex);
    }

    function componentForPage(pageId) {
        switch (String(pageId || "")) {
        case "overview":
            return overviewPageComponent;
        case "audio":
            return audioPageComponent;
        case "notifications":
            return notificationsPageComponent;
        case "bluetooth":
            return bluetoothPageComponent;
        case "wifi":
            return networkPageComponent;
        case "energy":
            return energyPageComponent;
        case "stats":
            return statsPageComponent;
        default:
            return null;
        }
    }

    function layoutReport() {
        const pages = [];
        for (let i = 0; i < root.dashboardTabs.length; ++i) {
            const tab = root.dashboardTabs[i];
            const showsPlayback = tab === root.features.audio.page || tab === root.dashboardMode.navigation.overview.page;
            const playback = showsPlayback ? root.features.audio.playback : null;
            const loader = selection.itemAt(i);
            const page = loader?.item;
            pages.push({
                tab,
                loaded: !!page,
                width: page?.width || 0,
                height: page?.height || 0,
                contentHeight: page?.implicitHeight || 0,
                mediaPlayerCount: page ? (playback?.players.length ?? 0) : 0,
                activeMediaTitle: page ? (playback?.primary?.title ?? "") : "",
                sessionActions: page?.sessionActionLayout?.() || []
            });
        }
        // A missing theme used to render rectangles instead of actual status glyphs.
        const missingOverviewIcons = TestMode.isActive ? [
            "view-grid-symbolic", "audio-volume-muted-symbolic", "audio-volume-high-symbolic",
            "display-brightness-high-symbolic", "network-wireless-offline-symbolic",
            "network-vpn-disconnected-symbolic", "bluetooth-disabled-symbolic",
            "notifications-symbolic", "notifications-disabled-symbolic",
            "power-profile-balanced-symbolic", "utilities-system-monitor-symbolic", "go-next-symbolic",
            "media-skip-backward-symbolic", "media-playback-pause-symbolic",
            "media-skip-forward-symbolic", "system-lock-screen-symbolic"
        ].filter(icon => !Quickshell.hasThemeIcon(icon)) : [];
        return { width: panelCard.width, height: panelCard.height, pages: pages, missingOverviewIcons };
    }

    anchors {
        top: true
        right: true
        bottom: true
        left: true
    }

    Component.onCompleted: {
        if (WlrLayershell)
            WlrLayershell.layer = WlrLayer.Overlay;
    }

    visible: root.dashboardVisible
    color: "transparent"
    mask: Region {
        item: inputSurface
    }

    readonly property real targetWidth: shellScreenState ? shellScreenState.dashboardWidth : 392
    readonly property real panelProgress: {
        if (!shellScreenState)
            return 0;
        switch (shellScreenState.dashboardPhase) {
        case "opening":
        case "open":
        case "switching":
            return 1;
        default:
            return 0;
        }
    }
    readonly property real backdropOpacity: root.panelProgress * 0.22

    Component {
        id: overviewPageComponent
        Overview {
            tabSwipeTarget: root
            modeController: root
            globalPresentationMode: root.presentationMode
            screenState: root.shellScreenState
            session: root.sessionState
            onSessionOperationRequested: operation => root.sessionOperationRequested(operation)
            pageSummary: root.dashboardMode.navigation.overview
            volume: root.features.audio
            nowPlaying: root.features.audio.playback.primary
            extraPlayers: root.features.audio.playback.extraPlayers
            brightness: root.features.energy.brightness
            quickToggles: root.dashboardMode.navigation.quickToggles
            quickStatus: root.dashboardMode.navigation.quickStatus
        }
    }

    Component {
        id: audioPageComponent
        Audio {
            tabSwipeTarget: root
            modeController: root
            globalPresentationMode: root.presentationMode
            domain: root.features.audio
        }
    }

    Component {
        id: notificationsPageComponent
        Notifications {
            tabSwipeTarget: root
            modeController: root
            globalPresentationMode: root.presentationMode
            domain: root.features.notifications
        }
    }

    Component {
        id: bluetoothPageComponent
        Bluetooth {
            tabSwipeTarget: root
            modeController: root
            globalPresentationMode: root.presentationMode
            domain: root.features.bluetooth
        }
    }

    Component {
        id: networkPageComponent
        Network {
            tabSwipeTarget: root
            modeController: root
            globalPresentationMode: root.presentationMode
            shellScreenState: root.shellScreenState
            networkState: root.features.network
            traffic: root.features.stats.traffic
        }
    }

    Component {
        id: energyPageComponent
        Energy {
            tabSwipeTarget: root
            modeController: root
            globalPresentationMode: root.presentationMode
            domain: root.features.energy
        }
    }

    Component {
        id: statsPageComponent
        SystemStats {
            tabSwipeTarget: root
            modeController: root
            globalPresentationMode: root.presentationMode
            domain: root.features.stats
        }
    }

    Shortcut {
        sequence: "Ctrl+D"
        enabled: root.dashboardVisible
        onActivated: root.togglePresentationMode()
    }

    Shortcut {
        sequence: "F2"
        enabled: root.dashboardVisible
        onActivated: root.togglePresentationMode()
    }

    Shortcut {
        sequence: "Alt+H"
        enabled: root.dashboardVisible && !!root.shellScreenState
        onActivated: root.stepDashboardTab(-1)
    }

    Shortcut {
        sequence: "Alt+L"
        enabled: root.dashboardVisible && !!root.shellScreenState
        onActivated: root.stepDashboardTab(1)
    }

    Shortcut {
        sequence: "Escape"
        enabled: root.dashboardVisible && !!root.shellScreenState
        onActivated: {
            const focused = inputSurface.Window.window?.activeFocusItem;
            if (focused && focused.confirming && typeof focused.cancelConfirmation === "function") {
                focused.cancelConfirmation();
                return;
            }
            if (selection.currentItem?.item?.closeLocalView?.())
                return;
            root.shellScreenState.closeDashboard();
        }
    }

    Item {
        id: inputSurface

        anchors.fill: parent
    }

    MouseArea {
        id: inputShield

        anchors.fill: inputSurface
        z: 0.5
        enabled: root.dashboardVisible
        acceptedButtons: Qt.AllButtons
        hoverEnabled: true
        preventStealing: true
        propagateComposedEvents: false
        scrollGestureEnabled: true
        onPressed: mouse => mouse.accepted = true
        onReleased: mouse => mouse.accepted = true
        onPositionChanged: mouse => mouse.accepted = true
        onWheel: wheel => wheel.accepted = true
        onDoubleClicked: mouse => mouse.accepted = true
        onPressAndHold: mouse => mouse.accepted = true
        onClicked: mouse => {
            mouse.accepted = true;
            if (mouse.x >= panelCard.x
                    || !root.shellScreenState
                    || root.shellScreenState.dashboardPhase !== "open")
                return;
            if (!(selection.currentItem?.item?.popupOpen || selection.currentItem?.popupOpen))
                root.shellScreenState.closeDashboard();
        }
    }

    Rectangle {
        anchors.fill: parent
        z: 0
        color: Config.colorWithOpacity(Config.styling.bg0, 1)
        opacity: root.backdropOpacity

        Animations.PanelBehavior on opacity {}
    }

    Item {
        id: panelCard
        z: 1
        visible: root.dashboardVisible
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        anchors.right: parent.right
        width: root.targetWidth
        clip: true

        Item {
            id: contentLayer
            width: parent.width
            height: parent.height
            x: (1 - root.panelProgress) * Config.spacing.lg
            opacity: root.panelProgress

            Animations.PanelBehavior on x {}
            Animations.PanelBehavior on opacity {}

            JoinedSurface {
                anchors.fill: parent
                color: Config.controlTones.backdrop
                radius: Math.min(Config.spacing.unit, Config.styling.shapeRadius)
                joinsAbove: true
            }

            SwipeView {
                id: selection
                anchors.fill: parent
                interactive: false
                clip: true
                Component.onCompleted: Qt.callLater(() => root.syncCurrentTab(false))

                WheelHandler {
                    acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad
                    orientation: Qt.Horizontal
                    blocking: true

                    onActiveChanged: {
                        if (!active)
                            root.resetTabSwipe();
                    }

                    onWheel: event => {
                        event.accepted = root.queueTabSwipeFromWheelEvent(event);
                    }
                }

                Repeater {
                    model: root.dashboardTabs

                    Loader {
                        id: pageLoader
                        required property string modelData
                        readonly property string pageId: modelData

                        sourceComponent: root.componentForPage(pageId)
                    }
                }
            }
        }

        Connections {
            target: root.shellScreenState
            enabled: root.shellScreenState !== null

            function onActiveTabChanged() {
                const animate = root.shellScreenState.dashboardPhase === "open";
                root.resetTabSwipe();
                root.syncCurrentTab(animate);
            }

            function onDashboardPhaseChanged() {
                if (root.shellScreenState.dashboardPhase !== "open")
                    root.resetTabSwipe();
                if (root.shellScreenState.dashboardPhase === "opening")
                    Qt.callLater(() => root.syncCurrentTab(false));
            }
        }
    }
}
