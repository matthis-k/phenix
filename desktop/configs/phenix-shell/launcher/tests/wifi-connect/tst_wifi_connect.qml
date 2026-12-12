import QtQuick
import QtTest
import "../backends" as Backend
import "../backends/actions" as Actions
import "../logic" as Logic
import "../policies" as Policies
import "../network" as NetworkView
import "../" as Launcher
import "../logic/WifiConnectQuery.js" as Query
import "../logic/RoutingTree.js" as Routes

TestCase {
    id: test
    name: "WifiConnect"
    when: windowShown

    QtObject {
        id: service
        property bool wifiAvailable: true
        property bool wifiEnabled: true
        property bool scanning: false
        property bool busy: false
        property var networks: []
        property int scans: 0
        property string connectedId: ""
        function rescan() { scans += 1; }
        function connectNetwork(id, options) { connectedId = id; }
        function isOpenNetwork(item) { return item.security === "Open"; }
        function securityLabel(item) { return item.security; }
        function wifiIconName(item) { return "network-wireless-symbolic"; }
    }
    QtObject {
        id: session
        property string query: ""
        property int generation: 1
        property var backends: [picker]
        property var routingTree: Routes.makeTree()
        property int refreshes: 0
        signal searchRequested(string query, int generation)
        onSearchRequested: function(text, revision) { refreshes++; }
    }
    QtObject {
        id: screen
        property string pending: ""
        function openWifiNetwork(id) { pending = id; }
    }

    NetworkView.NetworkInteractionState {
        id: dashboardInteraction
        networks: service.networks
        networkKeyFn: function(item) { return item.id; }
    }

    function test_password_handoff_prioritizes_target_and_clears_previous_input() {
        dashboardInteraction.unlockInteraction();
        const previous = service.networks[0];
        const target = service.networks[2];
        dashboardInteraction.lockInteractionFor(previous);
        dashboardInteraction.interactivePasswordText = "fixture-not-a-secret";
        dashboardInteraction.lockInteractionFor(target, true);
        compare(dashboardInteraction.interactiveNetworkKey, target.id);
        compare(dashboardInteraction.interactivePasswordText, "");
        compare(dashboardInteraction.displayedNetworks(service.networks)[0].id, target.id);
        dashboardInteraction.unlockInteraction();
        compare(dashboardInteraction.displayedNetworks(service.networks)[0].id, previous.id);
    }

    Backend.WifiConnectBackend {
        id: picker
        controller: session
        network: service
        shellScreenState: screen
        // Explicitly test the guard/timer against a fixture port, not nmcli.
        allowNetworkAccess: true
    }

    Actions.NetworkActions { id: networkActions }
    Backend.TreeBackendBase {
        id: desktopActions
        backendId: "desktop-actions"
        prewarmCompositeRootCache: false
        treeRoots: [networkActions.wifiNode()]
    }

    Policies.TokenFlowPolicies {}
    Policies.SwitchActionPolicy {}
    Policies.ExpandOnTrailingSpace {}
    Policies.ExpandRetainPolicies {}
    Policies.DiscoveryEvidencePolicy {}
    Policies.VisibleFlagPolicy {}
    Policies.FieldMatchPolicy { policyId: "field-match" }
    Logic.PolicyResolver { id: resolver; catalog: Launcher.PolicyRegistry.catalog }

    function search(query) {
        return Logic.Engine.search(Logic.BackendContract.adaptAll([picker]), query, {expandedNodeIds: {}},
            { routingTree: session.routingTree, policyResolver: resolver });
    }

    function searchWithDesktop(query) {
        return Logic.Engine.search(Logic.BackendContract.adaptAll([desktopActions, picker]), query,
            { expandedNodeIds: {} }, { routingTree: session.routingTree, policyResolver: resolver });
    }

    function test_bare_wifi_toggles_and_space_lists_actions() {
        const bare = searchWithDesktop("wifi");
        compare(bare.rows.map(row => row.title), ["Wi-Fi"]);
        const radio = bare.rows[0];
        compare(radio.switchActions.toggle.payload.op, "toggleWifi");
        compare(radio.actions.find(action => action.default).payload.op, "toggleWifi");
        const actions = searchWithDesktop("wifi ");
        compare(actions.rows.map(row => row.title), ["Connect to Wi-Fi","Toggle Wi-Fi","Turn Wi-Fi on","Turn Wi-Fi off"]);
        const child = actions.rows.find(row => row.title === "Connect to Wi-Fi");
        compare(child.metadata.replaceQuery, "wifi connect ");
        compare(service.scans, 0);
    }

    function test_action_matches_win_over_ssids_and_fallback_has_a_penalty() {
        service.networks = service.networks.concat([
            {id:"on",ssid:"on",security:"Open"}, {id:"off",ssid:"off",security:"Open"},
            {id:"office-wifi",ssid:"office",security:"WPA2"},
            {id:"bus",ssid:"On the bus",security:"Open"}
        ]);
        const on = searchWithDesktop("wifi on");
        compare(on.rows.map(row => row.title), ["Turn Wi-Fi on"]);
        compare(on.rows[0].actions[0].payload.enabled, true);
        compare(searchWithDesktop("wifi dis").rows.map(row => row.title), ["Turn Wi-Fi off"]);
        compare(searchWithDesktop("wifi off").rows.map(row => row.title), ["Turn Wi-Fi off"]);
        compare(searchWithDesktop("wifi turn on").rows.map(row => row.title), ["Turn Wi-Fi on"]);
        compare(searchWithDesktop("wifi con").rows.map(row => row.title), ["Connect to Wi-Fi"]);
        const implicit = searchWithDesktop("wifi office");
        const explicit = searchWithDesktop("wifi connect office");
        compare(implicit.rows.map(row => row.title), ["office"]);
        compare(explicit.rows.map(row => row.title), ["office"]);
        compare(implicit.rows[0].id, explicit.rows[0].id);
        verify(implicit.rows[0].score < explicit.rows[0].score);
        compare(searchWithDesktop("wifi connect off").rows.map(row => row.title), ["off", "office"]);
        compare(searchWithDesktop("wifi on the bus").rows.map(row => row.title), ["On the bus"]);
        compare(service.scans, 0);
    }

    function test_radio_state_updates_without_a_scan() {
        session.query = "wifi";
        picker.launcherOpen = true;
        service.wifiEnabled = false;
        tryCompare(session, "refreshes", 1);
        compare(searchWithDesktop("wifi").rows[0].switchState, false);
        compare(service.scans, 0);
        service.wifiEnabled = true;
    }

    function test_search_engine_publishes_scoped_results() {
        const all = search("wifi connect");
        verify(all.rows.some(row => row.title === "Wi-Fi SSID 1"), JSON.stringify(all.rows.map(row => row.title)));
        const current = all.rows.find(row => row.title === "Guest");
        verify(current !== undefined);
        compare(Logic.Rows.isSelectable(current, all.query), false);
        const filtered = search("wifi connect SSID 2");
        compare(filtered.rows.map(row => row.title), ["Wi-Fi SSID 2"]);
        compare(filtered.rows[0].metadata.recordUsage, false);
        const missing = search("wifi connect unknown-name");
        compare(missing.rows.map(row => row.title), ["No matching Wi-Fi networks"]);
        compare(Logic.Rows.isSelectable(missing.rows[0], missing.query), false);
        compare(search("vpn connect").rows.length, 0);
    }

    function init() {
        picker.launcherOpen = false;
        session.query = "";
        session.refreshes = 0;
        picker.lastScanAt = -1;
        service.wifiAvailable = true;
        service.scanning = false;
        service.busy = false;
        service.scans = 0;
        service.connectedId = "";
        screen.pending = "";
        service.networks = [
            {id:"weak", ssid:"Wi-Fi SSID 1", security:"Open", signalStrength:0.1},
            {id:"open-1", ssid:"Wi-Fi SSID 1", security:"Open", signalStrength:0.7},
            {id:"office", ssid:"Wi-Fi SSID 2", security:"WPA2", signalStrength:0.9},
            {id:"hotel", ssid:"Guest", security:"Open", connected:true, signalStrength:0.8},
            {id:"empty", ssid:"", security:"Open", signalStrength:1.0}
        ];
    }

    function rootFor(query) {
        return picker.rootNode({raw:query}, {directive:{raw:query}});
    }

    function test_strict_scope_and_route() {
        compare(Query.parse("Wi-Fi connect"), {kind:"networks",filter:"",implicit:false});
        compare(Query.parse("  : wiFi CONNECT  SSID   1  "), {kind:"networks",filter:"ssid 1",implicit:false});
        compare(Query.parse("WiFi").kind, "toggle");
        compare(Query.parse("WiFi ").kind, "actions");
        compare(Query.parse("wifi scan connect").implicit, true);
        compare(Query.parse("wifi connectmore").implicit, true);
        for (const raw of ["connect", "vpn connect", "the wifi connect", "wifilm"])
            compare(Query.parse(raw), null, raw);
        const route = Routes.routeQuery(session.routingTree, "Wi-Fi connect SSID 1");
        compare(route.endpoints.length, 1);
        compare(route.endpoints[0].node, picker);
        compare(route.strippedQuery, "SSID 1");
        compare(Routes.routeQuery(session.routingTree, "Wi-Fi connect").strippedQuery, "");
        compare(Routes.routeQuery(session.routingTree, "Wi-Fi SSID 1").strippedQuery, "SSID 1");
        compare(Routes.routeQuery(session.routingTree, "vpn connect").endpoints.length, 0);
    }

    function test_results_and_deduplication() {
        compare(rootFor("wifi connect").children.map(x => x.label), ["Guest", "Wi-Fi SSID 1", "Wi-Fi SSID 2"]);
        const rows = rootFor("wifi connect ssiD 1").children;
        compare(rows.length, 1);
        compare(rows[0].actionList[0].payload.networkId, "open-1");
        compare(rootFor("wifi connect not-here").children[0].actionList.length, 0);
        service.networks = [{id:"new-aps", ssid:"Wi-Fi SSID 1", security:"Open", signalStrength:0.9}];
        compare(rootFor("wifi connect ssid 1").children[0].id, rows[0].id);
    }

    function test_no_scans_on_typing_and_close_stops_polling() {
        session.query = "wifi";
        picker.launcherOpen = true;
        wait(20);
        compare(service.scans, 0);
        session.query = "wifi ";
        wait(20);
        compare(service.scans, 0);
        session.query = "wifi on";
        wait(20);
        compare(service.scans, 0);
        session.query = "wifi SSID 1";
        tryCompare(service, "scans", 1);
        session.query = "wifi connect";
        session.query = "wifi connect ssid";
        session.query = "wifi connect ssid 2";
        compare(picker.scanIfDue(picker.lastScanAt + picker.refreshInterval - 1), false);
        compare(service.scans, 1);
        service.busy = true;
        compare(picker.scanIfDue(picker.lastScanAt + picker.refreshInterval), false);
        service.busy = false;
        compare(picker.scanIfDue(picker.lastScanAt + picker.refreshInterval), true);
        compare(service.scans, 2);
        picker.launcherOpen = false;
        const previousRefreshes = session.refreshes;
        compare(picker.scanIfDue(picker.lastScanAt + picker.refreshInterval), false);
        service.networks = [];
        wait(70);
        compare(session.refreshes, previousRefreshes);
    }

    function test_streaming_updates_keep_current_query() {
        session.query = "wifi connect ssid 3";
        picker.launcherOpen = true;
        compare(rootFor(session.query).children[0].actionList.length, 0);
        service.networks = service.networks.concat({id:"later", ssid:"Wi-Fi SSID 3", security:"Open"});
        tryCompare(session, "refreshes", 1);
        compare(rootFor(session.query).children[0].actionList[0].payload.networkId, "later");
        compare(service.connectedId, "");
    }

    function test_explicit_selection_open_vs_secure_and_stale() {
        session.query = "wifi connect";
        picker.launcherOpen = true;
        const open = rootFor("wifi connect ssid 1").children[0];
        const secured = rootFor("wifi connect ssid 2").children[0];
        compare(service.connectedId, "");
        picker.activate(open, open.actionList[0]);
        compare(service.connectedId, "open-1");
        picker.activate(secured, secured.actionList[0]);
        compare(screen.pending, "office");
        compare(service.connectedId, "open-1");
        service.connectedId = "";
        service.networks = [];
        picker.activate(open, open.actionList[0]);
        compare(service.connectedId, "");
    }
}
