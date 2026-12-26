import QtQuick
import Quickshell
import qs.kernel
import qs.services

// The dashboard of one screen: which page is open, and its window. The bar,
// the launcher and the radial menu open pages through this.
Scope {
    id: root

    required property ScreenHost host

    property int dashboardWidth: 392
    readonly property var dashboardTabs: DashboardPresentation.tabOrder
    property string activeTab: ""
    property string pendingWifiNetworkId: ""
    // The role of the network link whose page should open.
    property string pendingNetworkLink: ""
    property string dashboardPhase: "closed"

    onActiveTabChanged: {
        if (activeTab !== "wifi") {
            pendingWifiNetworkId = "";
            pendingNetworkLink = "";
        }
    }

    function openWifiNetwork(id) {
        pendingNetworkLink = "";
        openDashboard("wifi");
        pendingWifiNetworkId = id || "";
    }
    function openNetworkLink(role) {
        pendingWifiNetworkId = "";
        openDashboard("wifi");
        pendingNetworkLink = role;
    }
    readonly property bool dashboardOpen: dashboardPhase !== "closed"
    readonly property bool barExpandedForDashboard: dashboardOpen
    readonly property int dashboardTransitionMs: Config.motion.medium

    function normalizeTab(tabName) {
        const normalized = tabName || "overview";
        return dashboardTabs.indexOf(normalized) >= 0 ? normalized : "overview";
    }

    function tabIndex(tabName) {
        const normalizedTab = normalizeTab(tabName);
        const index = dashboardTabs.indexOf(normalizedTab);
        return index >= 0 ? index : 0;
    }

    function isIndicatorActive(tabName) {
        const normalizedTab = normalizeTab(tabName);
        return activeTab === normalizedTab;
    }

    function finishTransition() {
        switch (dashboardPhase) {
        case "opening":
        case "switching":
            dashboardPhase = "open";
            break;
        case "closing":
            activeTab = "";
            dashboardPhase = "closed";
            break;
        default:
            break;
        }
    }

    function queueTransition() {
        if (dashboardTransitionMs <= 0) {
            finishTransition();
            return;
        }

        transitionTimer.restart();
    }

    function openDashboard(tabName) {
        const normalizedTab = normalizeTab(tabName);
        const sameTarget = dashboardOpen && activeTab === normalizedTab;

        if (sameTarget)
            return;

        activeTab = normalizedTab;
        dashboardPhase = dashboardOpen ? "switching" : "opening";
        queueTransition();
    }

    function stepDashboardTab(offset) {
        if (!dashboardOpen)
            return false;

        const nextTab = dashboardTabs[tabIndex(activeTab) + offset];
        if (!nextTab)
            return false;

        openDashboard(nextTab);
        return true;
    }

    function closeDashboard() {
        if (!dashboardOpen)
            return;

        dashboardPhase = "closing";
        queueTransition();
    }

    function toggleDashboard(tabName) {
        const normalizedTab = normalizeTab(tabName);

        if (isIndicatorActive(normalizedTab)) {
            closeDashboard();
            return;
        }

        openDashboard(normalizedTab);
    }

    property Timer transitionTimer: Timer {
        id: transitionTimer
        interval: root.dashboardTransitionMs
        onTriggered: root.finishTransition()
    }

    function layoutReport() {
        return {
            screen: host.screen.name,
            screenWidth: host.screen.width,
            screenHeight: host.screen.height,
            phase: dashboardPhase,
            activeTab,
            dashboardWidth,
            barStatusWidth: host.surfaces.bar?.rightStatusWidth ?? 0,
            panel: window.layoutReport()
        };
    }

    LiveWindow {
        id: window
        screen: root.host.screen
        shellScreenState: root
    }
}
