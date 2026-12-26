import QtQml
import qs.services

// What a feature such as Bluetooth shows in the bar and the dashboard. Plugins
// put it in the slot "features".
QtObject {
    required property DashboardDomain domain
    // Its tiles on the dashboard's overview. A ToggleDomain has a switch, and a
    // LevelDomain has no tile.
    property var tiles: [domain]
    // Its root is a StatusIcon. The bar sets `screenState`,
    // `indicatorStyle`, `leadingEdge` and `stripRadius`.
    property Component barIcon: null
    property bool barIconShown: true
    // Its root is a DashboardPage for the tab `domain.page`. The dashboard
    // sets `shellScreenState`, `tabSwipeTarget`, `modeController` and
    // `globalPresentationMode`.
    property Component page: null
    // Shown above the tiles of the overview. Its root needs `property var page`,
    // which becomes the overview, with `compactLayout` and `openDetails(tab)`.
    property Component overview: null
    property bool overviewShown: true
}
