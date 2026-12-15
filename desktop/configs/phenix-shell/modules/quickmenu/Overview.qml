pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import qs.services
import qs.components
import "overview"
import "../../services/domains" as Model
import "../../media" as Media

DashboardPage {
    id: root

    property var screenState: null
    required property DashboardDomain pageSummary
    required property Model.LevelDomain volume
    required property Media.PlayerState nowPlaying
    required property int extraPlayers
    required property Model.SessionState session
    signal sessionOperationRequested(string operation)
    required property Model.LevelDomain brightness
    required property list<Model.ToggleDomain> quickToggles
    required property list<DashboardDomain> quickStatus

    title: pageSummary.pageTitle
    accentColor: pageSummary.accent
    compactLayout: dashboardHeight > 0 && dashboardHeight < 600
    scrollable: dashboardHeight > 0 && implicitHeight > dashboardHeight
    readonly property real dashboardHeight: root.Window.window?.height ?? 0

    function openDetails(page) { screenState?.openDashboard(page); }
    function closeLocalView() { return sessionActions.cancelConfirmation(); }
    function sessionActionLayout() { return sessionActions.actionLayout(); }

    component Level: OverviewLevel {
        compactLayout: root.compactLayout
        navigationAvailable: root.screenState !== null
        onOpenRequested: page => root.openDetails(page)
        onMuteRequested: domain.muteRequested()
        onValueRequested: value => domain.valueModified(value)
    }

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

        Level { domain: root.volume }

        MediaPlayerCard {
            objectName: "quickSettingsNowPlaying"
            Layout.fillWidth: true
            implicitHeight: root.tileHeight
            compact: true
            playback: root.nowPlaying
            extraPlayers: root.extraPlayers
            monitoring: root.visible
            onDetailsRequested: root.openDetails(root.volume.page)
        }

        Level {
            domain: root.brightness
            visible: domain.available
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
