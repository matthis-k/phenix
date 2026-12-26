pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import qs.services
import qs.components
import "overview"
import "../../services/domains" as Model

DashboardPage {
    id: root

    property var screenState: null
    required property DashboardDomain pageSummary
    required property list<Model.Feature> sections
    required property Model.SessionState session
    signal sessionOperationRequested(string operation)
    required property list<Model.ToggleDomain> quickToggles
    required property list<DashboardDomain> quickStatus

    title: pageSummary.pageTitle
    accentColor: pageSummary.accent
    compactLayout: dashboardHeight > 0 && dashboardHeight < 600
    scrollable: dashboardHeight > 0 && implicitHeight > dashboardHeight
    readonly property real dashboardHeight: root.Window.window?.height ?? 0

    function openDetails(page) { screenState?.openDashboard(page); }
    function closeLocalView() { return sessionActions.cancelConfirmation(); }
    function layoutReport() {
        const report = {};
        for (let i = 0; i < sectionItems.count; ++i)
            Object.assign(report, sectionItems.itemAt(i)?.item?.layoutReport?.());
        return report;
    }
    function sessionActionLayout() { return sessionActions.actionLayout(); }

    component DomainGrid: SemanticGrid {
        id: grid
        required property var items
        property bool toggles: false
        Layout.fillWidth: true
        columns: 2
        uniformCellWidths: true

        Repeater {
            model: grid.items
            delegate: OverviewActionTile {
                required property var modelData
                domain: modelData
                toggle: grid.toggles ? modelData : null
                onToggleRequested: checked => toggle?.toggleRequested(checked)
                compactLayout: root.compactLayout
                navigationAvailable: root.screenState !== null
                onOpenRequested: page => root.openDetails(page)
            }
        }
    }

    SemanticColumn {
        Layout.fillWidth: true

        Repeater {
            id: sectionItems
            model: root.sections
            delegate: Loader {
                required property Model.Feature modelData
                Layout.fillWidth: true
                active: modelData.overviewShown
                visible: active
                sourceComponent: modelData.overview
                onLoaded: item.page = root
            }
        }
    }

    DomainGrid { items: root.quickToggles; toggles: true }
    DomainGrid { items: root.quickStatus }

    SessionActionsGrid {
        id: sessionActions
        session: root.session
        onOperationRequested: operation => root.sessionOperationRequested(operation)
        Layout.fillWidth: true
    }

    Connections {
        target: root.screenState
        function onActiveTabChanged() {
            if (root.screenState?.activeTab !== root.pageSummary.page) {
                sessionActions.dismissConfirmation();
            }
        }
        function onDashboardPhaseChanged() {
            if (!root.screenState?.dashboardOpen) {
                sessionActions.dismissConfirmation();
            }
        }
    }
}
