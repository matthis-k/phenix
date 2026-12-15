import QtQml
import qs.services

QtObject {
    id: root

    readonly property var tracer: Logger.scope("quickmenu.networkInteractionState", { category: "quickmenu" })
    readonly property var prof: Profiler.scope("quickmenu.networkInteractionState", { category: "quickmenu" })

    property string interactiveNetworkKey: ""
    property string interactiveSecurity: ""
    property string expandedNetworkKey: ""
    property bool interactiveShowAdvanced: false
    property bool interactiveShowPasswordInput: false
    property string interactivePasswordText: ""
    property string interactiveErrorText: ""
    property var frozenNetworkOrder: []
    property var networks: []
    property var networkKeyFn: null

    readonly property bool interactionLocked: interactiveNetworkKey !== ""

    function networkKey(network) {
        return networkKeyFn ? networkKeyFn(network) : "";
    }

    function applyFrozenOrder(networks) {
        const order = new Map();
        for (let i = 0; i < frozenNetworkOrder.length; ++i)
            order.set(frozenNetworkOrder[i], i);

        const items = networks.slice();
        items.sort((a, b) => {
            const aIndex = order.has(networkKey(a)) ? order.get(networkKey(a)) : Number.MAX_SAFE_INTEGER;
            const bIndex = order.has(networkKey(b)) ? order.get(networkKey(b)) : Number.MAX_SAFE_INTEGER;
            if (aIndex !== bIndex)
                return aIndex - bIndex;
            return 0;
        });

        return items;
    }

    function lockInteractionFor(network, prioritize) {
        tracer.debug("lockInteractionFor", function() { return { networkKey: networkKey(network), wasLocked: interactionLocked }; });
        const key = networkKey(network);
        if (!key)
            return;
        if (!interactionLocked)
            frozenNetworkOrder = root.networks.map(candidate => networkKey(candidate));
        if (prioritize)
            frozenNetworkOrder = [key].concat(frozenNetworkOrder.filter(candidate => candidate !== key));
        if (root.expandedNetworkKey !== key)
            root.expandedNetworkKey = "";
        const security = String(network.security ?? "");
        if (interactiveNetworkKey !== key || interactiveSecurity !== security) {
            interactiveShowAdvanced = false;
            interactiveShowPasswordInput = false;
            interactivePasswordText = "";
            interactiveErrorText = "";
        }
        interactiveSecurity = security;
        interactiveNetworkKey = key;
    }

    function detailsExpandedFor(network) {
        const key = networkKey(network);
        return key !== "" && root.expandedNetworkKey === key;
    }

    function toggleDetailsFor(network) {
        const key = networkKey(network);
        if (!key)
            return;
        if (root.interactionLocked && root.interactiveNetworkKey !== key)
            root.unlockInteraction();
        root.expandedNetworkKey = root.expandedNetworkKey === key ? "" : key;
    }

    function unlockInteraction() {
        tracer.info("unlockInteraction", function() { return {}; });
        interactiveNetworkKey = "";
        interactiveSecurity = "";
        interactiveShowAdvanced = false;
        interactiveShowPasswordInput = false;
        interactivePasswordText = "";
        interactiveErrorText = "";
        frozenNetworkOrder = [];
    }

    function validateSelection(networks) {
        if (!interactionLocked)
            return;
        const current = networks.find(network => networkKey(network) === interactiveNetworkKey);
        if (!current || String(current.security ?? "") !== interactiveSecurity)
            unlockInteraction();
    }

    function displayedNetworks(networks) {
        return interactionLocked ? applyFrozenOrder(networks) : networks;
    }
}
