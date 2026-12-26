import QtQml
import qs.services
import "VpnConnectQuery.js" as VpnQuery

// The launcher's VPN results: the switch under Networking and the destination
// picker of "vpn ...". Fills "launcher.actions", see DesktopActionsBackend.
QtObject {
    id: root

    // A VpnDomain, or a fixture with its state.
    required property var vpn
    property var pathPolicy: VpnQuery.defaultPathPolicy
    readonly property string service: "vpn"
    readonly property var route: ({ pattern: "^[vV][pP][nN](?:$|\\s.*)", priority: 121, combine: "exclusive", afterEmpty: "stop" })
    signal changed()

    property Connections observed: Connections {
        target: root.vpn
        function onRequestedChanged() { root.changed(); }
        function onConnectedChanged() { root.changed(); }
        function onConnectingChanged() { root.changed(); }
    }

    function execute(payload) { return vpn.executePayload(payload); }

    function scopeRoot(query, context, host) {
        const raw = context && context.directive ? context.directive.raw : "";
        const intent = VpnQuery.parse(raw);
        if (!intent)
            return null;
        const scope = { behavior: { providerDiscovery: true } };
        if (intent.kind === "settings") {
            if (!host.shellScreenState)
                return null;
            const action = host.actionDto("open-settings", qsTr("Open settings"), { service: "dashboard", tab: "wifi", link: "vpn" });
            return host.backendRootDto([row("settings", qsTr("VPN Settings"), action, 0.99)], scope);
        }
        function row(id, title, action, score, subtitle, evidence) {
            if (action) action.default = true;
            return host.nodeDto({ id: "desktop-actions:vpn-picker:" + id, label: title,
                subtitle: subtitle || "", icon: "network-vpn-symbolic",
                kind: action ? "backend-result" : "status", showWhenQueryEmpty: true,
                behavior: { selectable: !!action },
                evaluationProfile: host.profiles.leaf({ strategies: [], evidence: ["provider-discovery"] }),
                actionList: action ? [action] : [],
                meta: Object.assign({ recordUsage: false, discovery: { request: raw, score: score },
                    replaceQuery: action && action.payload && action.payload.replaceQuery || "" }, evidence || {})
            });
        }
        const connectDefault = host.actionDto("connect-default", qsTr("Connect to Default"),
            { service: "vpn", op: "connect", destination: "default" });
        connectDefault.default = true;
        if (intent.kind === "connect-default")
            return host.backendRootDto([row("destinations", qsTr("Connect to VPN"), connectDefault, 0.98,
                qsTr("Default"), { showSubtitle: true, actionHint: qsTr("Connect to Default") })], scope);
        const fixtureNetwork = TestMode.isActive && host.fixtureTree
            ? host.fixtureTree.find(group => group.id === "networking") : null;
        const fixtureVpn = fixtureNetwork && (fixtureNetwork.children || []).find(node => node.id === "networking_vpn");
        const destinations = fixtureVpn
            ? fixtureVpn.children.map(node => ({ id: node.id, label: node.title, value: node.action.destination }))
            : vpn.destinations || [];
        const resolution = VpnQuery.resolve(destinations, intent, pathPolicy);
        const children = resolution.ranked.slice(0, host.maxResults).map((hit, index) => {
            const candidate = hit.item;
            const configured = candidate.kind === "default";
            return row(encodeURIComponent(candidate.id), configured ? qsTr("Default") : candidate.name,
                host.actionDto("connect", qsTr("Connect"), { service: "vpn", op: "connect", destination: candidate.value }),
                0.99 - hit.penalty - index * 0.005, configured ? qsTr("Nix-configured destination") : candidate.subtext,
                { queryPath: hit.path, pathPenalty: hit.penalty });
        });
        if (!children.length)
            children.push(row("empty", qsTr("No matching VPN destinations"), null, 0.9));
        const browse = intent.kind === "browse" ? host.actionDto("browse", qsTr("Browse destinations"),
            { replaceQuery: "vpn connect " }) : null;
        if (browse) browse.default = true;
        const defaultAction = intent.kind === "connect-browse" ? connectDefault : browse;
        const group = host.discoveryGroupDto(raw, "desktop-actions:vpn-picker:destinations",
            browse ? qsTr("Choose VPN destination") : qsTr("Connect to VPN"), children,
            0.98 - resolution.pathPenalty, defaultAction, "network-vpn-symbolic",
            intent.kind === "connect-browse" ? { meta: { actionHint: qsTr("Connect to Default") } } : undefined);
        return host.backendRootDto([group], scope);
    }

    function networkNode(host) {
        return {
            id: "vpn",
            display: {
                title: qsTr("VPN"),
                subtitle: vpn.connected && vpn.country ? vpn.country : "",
                icon: "network-vpn-symbolic",
                iconColor: vpn.iconColor
            },
            match: {
                aliases: ["vpn", "connect to"],
                evaluationProfile: host.profiles.switcher()
            },
            template: "switch",
            interactions: !host.shellScreenState ? {} : {
                settings: {
                    label: qsTr("VPN Settings"),
                    recipe: [["run-service", { service: "dashboard", tab: "wifi", link: "vpn" }]],
                    dismiss: "dismiss"
                }
            },
            switchState: vpn.requested ?? (vpn.connected || vpn.connecting),
            behavior: {
                requireSwitchSubject: true,
                filterChildren: true,
                depthPenalty: 1,
                exploration: { descend: false },
                intentProjection: {
                    subjects: "children",
                    requireParentMatch: true,
                    minParentScore: 0.05,
                    minSubjectScore: 0.18,
                    minResidualCoverage: 1,
                    unusedTokenPenalty: 0.1
                }
            },
            switchActions: {
                toggle: switchAction("toggle", qsTr("Toggle"), null,
                    { service: "vpn", op: "toggle" },
                    ["toggle", "switch"], null),
                on: switchAction("on", qsTr("Connect"), true,
                    { service: "vpn", op: "connect" },
                    ["on", "connect", "start"],
                    { title: qsTr("Connect VPN"), subtitle: qsTr("Connect using the default destination"), icon: "network-vpn-symbolic" }),
                off: switchAction("off", qsTr("Disconnect"), false,
                    { service: "vpn", op: "disconnect" },
                    ["off", "disconnect", "stop"],
                    { title: qsTr("Disconnect VPN"), subtitle: qsTr("End the active VPN connection"), icon: "network-vpn-symbolic" })
            },
            children: destinationNodes(host)
        };
    }

    function destinationNodes(host) {
        return (vpn.destinations || []).slice().sort(function(a, b) {
            return root.destinationRank(a) - root.destinationRank(b)
                || String(a.label || a.name || "").localeCompare(String(b.label || b.name || ""));
        }).map(function(destination) {
            var name = destination.label || destination.name || destination.value;
            var subtitle = root.destinationSubtitle(destination);
            var active = root.destinationActive(destination);
            return {
                id: destination.name,
                display: {
                    title: name,
                    subtitle: subtitle,
                    icon: "network-vpn-symbolic",
                    iconColor: active ? Config.styling.good : destination.kind === "group" ? Config.styling.info : Config.styling.text1
                },
                match: {
                    aliases: [destination.name, destination.label, destination.value].filter(Boolean),
                    evaluationProfile: host.profiles.switcher()
                },
                template: "switch",
                behavior: { requireSwitchSubject: true },
                switchState: active,
                switchActions: {
                    on: switchAction("on", qsTr("Connect"), true,
                        { service: "vpn", op: "connect", destination: destination.value },
                        ["on", "connect", "start"],
                        { title: qsTr("Connect to VPN %1").arg(name), subtitle: subtitle, icon: "network-vpn-symbolic" }),
                    off: switchAction("off", qsTr("Disconnect"), false,
                        { service: "vpn", op: "disconnect", destination: destination.value },
                        ["off", "disconnect", "stop"],
                        { title: qsTr("Disconnect from VPN %1").arg(name), subtitle: subtitle, icon: "network-vpn-symbolic" })
                }
            };
        });
    }

    function destinationActive(destination) {
        if (!vpn.connected || destination.kind !== "country")
            return false;
        return normalize(destination.value) === normalize(vpn.country);
    }

    function destinationSubtitle(destination) {
        if (destination.kind === "fastest")
            return qsTr("Fastest available destination");
        if (destination.kind === "group")
            return qsTr("VPN region");
        return qsTr("VPN country");
    }

    function destinationRank(destination) {
        return destination.kind === "fastest" ? 0 : destination.kind === "group" ? 1 : 2;
    }

    function normalize(value) {
        return String(value || "").trim().toLowerCase();
    }

    function switchAction(id, title, state, payload, aliases, presentation) {
        return {
            id: id,
            title: title,
            state: state,
            aliases: aliases || [],
            presentation: presentation || null,
            payload: payload || {}
        };
    }
}
