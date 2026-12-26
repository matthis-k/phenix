import QtQml
import qs.services

// What a feature such as Bluetooth shows in the bar and the dashboard. Plugins
// put it in the slot "features". The dashboard's overview also gets a tile for
// `domain`, with a switch if that is a ToggleDomain.
QtObject {
    required property DashboardDomain domain
    // Its root is a StatusIcon. The bar sets `screenState`, `indicatorStyle`.
    property Component barIcon: null
    // Its root is a DashboardPage for the tab `domain.page`. The dashboard
    // sets `tabSwipeTarget`, `modeController`, `globalPresentationMode`.
    property Component page: null
}
