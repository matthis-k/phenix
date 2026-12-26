pragma ComponentBehavior: Bound

import QtQuick
import "backends" as Backends
import "../../services/domains" as Model

// Owns the query, enabled providers, result selection, and command routing.
// The window supplies capabilities and responds to launch/query requests.
Item {
    id: root
    visible: false

    required property Model.FeatureSet features
    property var actionExtensions: []
    required property Model.DashboardNavigation dashboardNavigation
    required property QtObject sessionCommands
    required property var applicationEntries
    property var shellScreenState: null
    property bool presented: false
    property var runScreenshot: null
    property var providerExtensions: []
    property int maxResultsPerBackend: 5
    property int maxResults: 12
    signal applicationRequested(var command, string desktopId)
    readonly property alias controller: engine
    property alias query: engine.query

    property string backendSet: "all"
    property var backendSets: ({
        "all": [backendsBackend, desktopActionsBackend, wifiConnectBackend, calculatorBackend, desktopBackend, filesBackend, webBackend, workerTestBackend],
        "desktop": [desktopBackend],
        "dmenu": [desktopBackend, calculatorBackend, filesBackend]
    })
    readonly property var allBackends: [backendsBackend, desktopActionsBackend, wifiConnectBackend, calculatorBackend, desktopBackend, filesBackend, webBackend, workerTestBackend]
    property var backends: root.backendSets[root.backendSet] || root.backendSets.all

    function useBackends(selection) {
        if (selection === undefined) {
            backends = backendSets[backendSet] || backendSets.all;
        } else if (typeof selection === "string") {
            backends = backendSets[selection] || backendSets.all;
        } else if (Array.isArray(selection)) {
            backends = typeof selection[0] === "string"
                ? allBackends.filter(backend => backend && selection.includes(backend.backendId))
                : selection;
        }
    }

    function requestLaunch(command, desktopId) {
        applicationRequested(command, desktopId || "");
    }

    Backends.DesktopAppsBackend {
        id: desktopBackend
        backgroundIndex: true
        onCatalogPublished: {
            if (root.presented && root.query.trim() && root.backends.includes(desktopBackend))
                engine.updateQuery(root.query);
        }
        applicationEntries: root.applicationEntries
        launchApplication: root.requestLaunch
        backendId: "desktop"
        maxResults: root.maxResultsPerBackend
        controller: root.controller
    }

    Backends.BackendsBackend {
        id: backendsBackend
        backendId: "backends"
        describedBackends: root.allBackends
        controller: root.controller
    }

    Backends.DesktopActionsBackend {
        id: desktopActionsBackend
        features: root.features
        extensions: root.actionExtensions
        dashboardNavigation: root.dashboardNavigation
        launchApplication: root.requestLaunch
        shellScreenState: root.shellScreenState
        controller: root.controller
    }

    Backends.WifiConnectBackend {
        id: wifiConnectBackend
        network: root.features.network.wifi
        shellScreenState: root.shellScreenState
        launcherOpen: root.presented
        controller: root.controller
    }

    Backends.CalculatorBackend {
        id: calculatorBackend
        backendId: "calculator"
        controller: root.controller
    }

    Backends.WebSearchBackend {
        id: webBackend
        launchApplication: root.requestLaunch
        backendId: "web"
        controller: root.controller
    }

    Backends.FilesBackend {
        id: filesBackend
        applicationEntries: root.applicationEntries
        launchApplication: root.requestLaunch
        backendId: "files"
        controller: root.controller
    }

    Backends.WorkerTestBackend {
        id: workerTestBackend
        backendId: "worker-test"
        controller: root.controller
    }

    LauncherController {
        id: engine
        features: root.features
        actionExtensions: root.actionExtensions
        sessionCommands: root.sessionCommands
        dashboardCommands: root.shellScreenState
        runScreenshot: root.runScreenshot
        backends: root.backends
        providerExtensions: root.providerExtensions
        reservedProviderScopes: root.allBackends.reduce((scopes, backend) => scopes.concat(backend.helpPrefixes || []), [])
        maxResults: root.maxResults
        acceptsActions: root.presented
    }
}
