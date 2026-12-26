import QtQuick
import QtTest
import "../backends" as Backend
import "../logic" as Logic
import "../policies" as Policies
import "../../network" as Network
import "../" as Launcher
import "../../network/WifiConnectQuery.js" as Query
import "../logic/RoutingTree.js" as Routes
import "../logic/EvaluationProfiles.js" as Profiles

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
        readonly property string accent: "#89b4fa"
        readonly property string wifiStatusIconName: "network-wireless-symbolic"
    }
    QtObject {
        id: session
        property string query: ""
        property int generation: 1
        property var backends: [desktopActions]
        property var routingTree: Routes.makeTree()
        property int refreshes: 0
    }

    Network.NetworkInteractionState {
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

    Network.NetworkActions {
        id: picker
        // Test the guard and the timer with a fixture, not nmcli.
        allowScans: true
        network: QtObject {
            readonly property QtObject wifi: service
            readonly property QtObject wired: QtObject { property bool connected: false }
        }
        // The launcher searches again if it is open.
        onChanged: if (desktopActions.open) { session.refreshes++; desktopActions.look(session.query); }
    }

    Backend.TreeBackendBase {
        id: desktopActions
        property bool open: false
        property bool dashboard: true
        readonly property var extensions: [picker]
        readonly property var profiles: ({ leaf: Profiles.leafProfile, group: Profiles.groupProfile, switcher: Profiles.switchProfile })
        function hasPage(tab) { return dashboard; }
        function pageInteractions(label, payload) { return {}; }
        function look(query) { return rootNode({raw:query}, {directive:{raw:query}}); }
        backendId: "desktop-actions"
        controller: session
        prewarmCompositeRootCache: false
        scopedRootProvider: (query, context) => picker.scopeRoot(query, context, desktopActions)
        routes: picker.route
        treeRoots: [picker.wifiNode(desktopActions)]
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
        return Logic.Engine.search(Logic.BackendContract.adaptAll([desktopActions]), query,
            { expandedNodeIds: {} }, { routingTree: session.routingTree, policyResolver: resolver });
    }

    function test_bare_wifi_toggles_and_space_lists_actions() {
        const bare = search("wifi");
        compare(bare.rows.map(row => row.title), ["Wi-Fi"]);
        const radio = bare.rows[0];
        compare(radio.switchActions.toggle.payload.op, "toggleWifi");
        compare(radio.actions.find(action => action.default).payload.op, "toggleWifi");
        const actions = search("wifi ");
        compare(actions.rows.map(row => row.title), ["Connect to Wi-Fi","Wi-Fi Settings","Toggle Wi-Fi","Turn Wi-Fi on","Turn Wi-Fi off"]);
        const child = actions.rows.find(row => row.title === "Connect to Wi-Fi");
        compare(child.metadata.replaceQuery, "wifi connect ");
        compare(service.scans, 0);
    }

    function test_connect_group_opens_quick_settings_without_joining() {
        session.query = "wifi con";
        desktopActions.open = true;
        const parent = search(session.query).rows[0];
        verify(parent.metadata.explicitSelection);
        verify(parent.children.length > 1);
        verify(parent.children.every(child => child.metadata.explicitSelection));
        compare(parent.actions[0].payload, {service:"dashboard", tab:"wifi"});
        const settings = search("wifi settings").rows;
        compare(settings.map(row => row.title), ["Wi-Fi Settings"]);
        compare(settings[0].actions[0].payload, parent.actions[0].payload);
        compare(settings[0].children.length, 0);
        verify(!settings[0].switchActions);
        compare(service.connectedId, "");
    }

    function test_action_matches_win_over_ssids_and_fallback_has_a_penalty() {
        service.networks = service.networks.concat([
            {id:"on",ssid:"on",security:"Open"}, {id:"off",ssid:"off",security:"Open"},
            {id:"office-wifi",ssid:"office",security:"WPA2"},
            {id:"bus",ssid:"On the bus",security:"Open"}
        ]);
        const on = search("wifi on");
        compare(on.rows.map(row => row.title), ["Turn Wi-Fi on"]);
        compare(on.rows[0].actions[0].payload.enabled, true);
        compare(search("wifi dis").rows.map(row => row.title), ["Turn Wi-Fi off"]);
        compare(search("wifi off").rows.map(row => row.title), ["Turn Wi-Fi off"]);
        compare(search("wifi turn on").rows.map(row => row.title), ["Turn Wi-Fi on"]);
        const early = search("wifi con").rows[0];
        compare(early.nodeId, "wifi-connect:networks");
        compare(early.children.map(row => row.nodeId),
            search("wifi con ").rows[0].children.map(row => row.nodeId));
        const implicit = search("wifi office");
        const explicit = search("wifi connect office");
        compare(implicit.rows.map(row => row.title), ["Connect to Wi-Fi"]);
        compare(explicit.rows.map(row => row.title), ["Connect to Wi-Fi"]);
        compare(implicit.rows[0].id, explicit.rows[0].id);
        compare(implicit.rows[0].children.map(row => row.title), ["office"]);
        compare(explicit.rows[0].children.map(row => row.title), ["office"]);
        compare(implicit.rows[0].children[0].id, explicit.rows[0].children[0].id);
        verify(implicit.rows[0].children[0].score < explicit.rows[0].children[0].score);
        compare(search("wifi connect off").rows[0].children.map(row => row.title), ["off", "office"]);
        compare(search("wifi on the bus").rows[0].children.map(row => row.title), ["On the bus"]);
        compare(service.scans, 0);
    }

    function test_abbreviated_connect_keeps_filtering_and_full_name_is_accessible() {
        service.networks = service.networks.concat([
            {id:"studio",ssid:"Studio",security:"Open"},
            {id:"literal-settings",ssid:"Settings",security:"Open"}
        ]);
        const complete = search("wifi connect studio").rows[0];
        compare(complete.children.map(row => row.title), ["Studio"]);
        const abbreviated = search("wifi con studio ").rows[0];
        compare(abbreviated.id, complete.id);
        compare(abbreviated.children.map(row => row.nodeId), complete.children.map(row => row.nodeId));
        compare(search("wifi settings ").rows[0].title, "Wi-Fi Settings");
        compare(search("wifi connect settings").rows[0].children.map(row => row.title), ["Settings"]);
    }

    function test_connect_step_wins_without_hiding_precise_shortcut() {
        service.networks = service.networks.concat([
            {id:"literal",ssid:"Con Studio",security:"Open", signalStrength:1},
            {id:"studio",ssid:"Studio",security:"WPA2", signalStrength:0.1}
        ]);
        const grouped = search("wifi con studio").rows[0];
        compare(grouped.nodeId, "wifi-connect:networks");
        verify(grouped.metadata.explicitSelection);
        compare(grouped.children.map(row => row.title), ["Studio", "Con Studio"]);
        compare(grouped.children.map(row => row.metadata.queryPath), ["abbreviated-connect", "shortcut"]);
        verify(grouped.children[0].metadata.pathPenalty < grouped.children[1].metadata.pathPenalty);
        compare(search("wifi con studio ").rows[0].children.map(row => row.id), grouped.children.map(row => row.id));
        compare(search("wifi studio").rows[0].children.filter(row => row.title === "Studio")[0].metadata.queryPath, "shortcut");
        compare(search("wifi connect con studio").rows[0].children.map(row => row.title), ["Con Studio"]);

        // The precedence belongs to the provider's cost policy, not the
        // parser. The opposite policy uses the same competing paths.
        const initial = picker.pathPolicy;
        try {
            picker.pathPolicy = { abbreviatedStep: 0.19, skippedStep: 0.01 };
            compare(search("wifi con studio").rows[0].children.map(row => row.title), ["Con Studio", "Studio"]);
        } finally {
            picker.pathPolicy = initial;
        }

        service.networks = service.networks.filter(network => network.id !== "studio");
        const only = search("wifi con studio").rows[0].children;
        compare(only.map(row => row.title), ["Con Studio"]);
        compare(only[0].actions[0].payload.networkId, "literal");
    }

    function test_radio_state_updates_without_a_scan() {
        session.query = "wifi";
        desktopActions.open = true;
        service.wifiEnabled = false;
        tryCompare(session, "refreshes", 1);
        compare(search("wifi").rows[0].switchState, false);
        compare(service.scans, 0);
        service.wifiEnabled = true;
    }

    function test_connect_has_one_expandable_section_with_four_networks() {
        service.networks = service.networks.concat({id:"workshop", ssid:"Workshop", security:"WPA2"});
        const result = search("wifi connect");
        compare(result.rows.map(row => row.title), ["Connect to Wi-Fi"]);
        const group = result.rows[0];
        verify(group.alwaysExpanded);
        verify(group.expandable);
        compare(group.actions.map(action => action.id), ["open-wifi-settings"]);
        compare(group.children.map(row => row.title), ["Guest", "Wi-Fi SSID 1", "Wi-Fi SSID 2", "Workshop"]);
        verify(group.children.every(row => row.depth === group.depth + 1));
    }

    function test_search_engine_publishes_scoped_results() {
        const all = search("wifi connect");
        const allNetworks = all.rows[0].children;
        verify(allNetworks.some(row => row.title === "Wi-Fi SSID 1"), JSON.stringify(allNetworks.map(row => row.title)));
        const current = allNetworks.find(row => row.title === "Guest");
        verify(current !== undefined);
        compare(Logic.Rows.isSelectable(current, all.query), false);
        compare(current.metadata.statusHint, "Connected");
        compare(current.actions.length, 0);
        const filtered = search("wifi connect SSID 2");
        compare(filtered.rows[0].id, all.rows[0].id);
        const matching = filtered.rows[0].children;
        compare(matching.map(row => row.title), ["Wi-Fi SSID 2"]);
        compare(matching[0].metadata.recordUsage, false);
        compare(matching[0].metadata.actionHint, "Connect…");
        compare(matching[0].actions[0].label, "Open network setup");
        const missing = search("wifi connect unknown-name");
        const statuses = missing.rows[0].children;
        compare(statuses.map(row => row.title), ["No matching Wi-Fi networks"]);
        compare(Logic.Rows.isSelectable(statuses[0], missing.query), false);
        service.scanning = true;
        compare(search("wifi connect unknown-name").rows[0].children[0].title, "Looking for Wi-Fi networks…");
        service.wifiAvailable = false;
        compare(search("wifi connect").rows[0].children[0].title, "Wi-Fi is unavailable or turned off");
        compare(search("vpn connect").rows.length, 0);
    }

    function init() {
        desktopActions.open = false;
        session.query = "";
        session.refreshes = 0;
        picker.lastScanAt = -1;
        service.wifiAvailable = true;
        service.scanning = false;
        service.busy = false;
        service.scans = 0;
        service.connectedId = "";
        desktopActions.dashboard = true;
        picker.viewed = "";
        picker.scanTimer.stop();
        service.networks = [
            {id:"weak", ssid:"Wi-Fi SSID 1", security:"Open", signalStrength:0.1},
            {id:"open-1", ssid:"Wi-Fi SSID 1", security:"Open", signalStrength:0.7},
            {id:"office", ssid:"Wi-Fi SSID 2", security:"WPA2", signalStrength:0.9},
            {id:"hotel", ssid:"Guest", security:"Open", connected:true, signalStrength:0.8},
            {id:"empty", ssid:"", security:"Open", signalStrength:1.0}
        ];
    }

    function rootFor(query) {
        return desktopActions.look(query);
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
        compare(route.endpoints[0].node, desktopActions);
        compare(route.strippedQuery, "SSID 1");
        compare(Routes.routeQuery(session.routingTree, "Wi-Fi connect").strippedQuery, "");
        compare(Routes.routeQuery(session.routingTree, "Wi-Fi SSID 1").strippedQuery, "SSID 1");
        compare(Routes.routeQuery(session.routingTree, "vpn connect").endpoints.length, 0);
    }

    function networksFor(query) {
        const group = rootFor(query).children[0];
        compare(group.id, "wifi-connect:networks");
        return group.children;
    }

    function test_results_and_deduplication() {
        compare(networksFor("wifi connect").map(x => x.label), ["Guest", "Wi-Fi SSID 1", "Wi-Fi SSID 2"]);
        const rows = networksFor("wifi connect ssiD 1");
        compare(rows.length, 1);
        compare(rows[0].actionList[0].payload.networkId, "open-1");
        compare(networksFor("wifi connect not-here")[0].actionList.length, 0);
        service.networks = [{id:"new-aps", ssid:"Wi-Fi SSID 1", security:"Open", signalStrength:0.9}];
        compare(networksFor("wifi connect ssid 1")[0].id, rows[0].id);
    }

    function type(query) {
        session.query = query;
        return desktopActions.look(query);
    }

    function test_no_scans_on_typing_and_close_stops_polling() {
        desktopActions.open = true;
        for (const query of ["wifi", "wifi ", "wifi on"]) {
            type(query);
            wait(20);
            compare(service.scans, 0);
        }
        type("wifi SSID 1");
        tryCompare(service, "scans", 1);
        for (const query of ["wifi connect", "wifi connect ssid", "wifi connect ssid 2"])
            type(query);
        wait(20);
        compare(service.scans, 1);
        verify(picker.scanTimer.running);
        compare(picker.scanIfDue(picker.lastScanAt + picker.scanInterval - 1), false);
        service.busy = true;
        compare(picker.scanIfDue(picker.lastScanAt + picker.scanInterval), false);
        service.busy = false;
        compare(picker.scanIfDue(picker.lastScanAt + picker.scanInterval), true);
        compare(service.scans, 2);

        // The timer asks the launcher, which goes on only while it shows networks.
        picker.scanTimer.stop();
        picker.lastScanAt = 0;
        picker.scanTimer.triggered();
        tryCompare(service, "scans", 3);
        verify(picker.scanTimer.running);
        desktopActions.open = false;
        picker.scanTimer.stop();
        picker.lastScanAt = 0;
        const previousRefreshes = session.refreshes;
        picker.scanTimer.triggered();
        service.networks = [];
        wait(20);
        compare(session.refreshes, previousRefreshes);
        compare(service.scans, 3);
        verify(!picker.scanTimer.running);
    }

    function test_streaming_updates_keep_current_query() {
        desktopActions.open = true;
        type("wifi connect ssid 3");
        compare(networksFor(session.query)[0].actionList.length, 0);
        const before = session.refreshes;
        service.networks = service.networks.concat({id:"later", ssid:"Wi-Fi SSID 3", security:"Open"});
        verify(session.refreshes > before);
        compare(networksFor(session.query)[0].actionList[0].payload.networkId, "later");
        compare(service.connectedId, "");
    }

    function test_explicit_selection_open_vs_secure_and_stale() {
        const open = networksFor("wifi connect ssid 1")[0].actionList[0].payload;
        const secured = networksFor("wifi connect ssid 2")[0].actionList[0].payload;
        compare(service.connectedId, "");
        verify(picker.execute(open));
        compare(service.connectedId, "open-1");
        compare(secured, {service:"dashboard", tab:"wifi", network:"office"});
        service.connectedId = "";
        verify(!picker.execute({service:"network", op:"join", networkId:"office"}));
        service.networks = [];
        verify(!picker.execute(open));
        compare(service.connectedId, "");
    }

    function test_without_the_network_page_only_open_networks_can_be_chosen() {
        desktopActions.dashboard = false;
        compare(networksFor("wifi connect ssid 1")[0].actionList.length, 1);
        const secured = networksFor("wifi connect ssid 2")[0];
        compare(secured.actionList.length, 0);
        compare(secured.meta.statusHint, "Needs a password");
        compare(rootFor("wifi connect").children[0].actionList.length, 0);
        compare(rootFor("wifi settings").children.length, 0);
    }
}
