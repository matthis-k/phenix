import QtQml
import qs.services

QtObject {
    id: root
    required property var deviceKeyFn

    readonly property var tracer: Logger.scope("quickmenu.bluetoothInteractionState", { category: "quickmenu" })
    readonly property var prof: Profiler.scope("quickmenu.bluetoothInteractionState", { category: "quickmenu" })

    property string interactiveDeviceKey: ""
    property string expandedDeviceKey: ""
    property bool interactiveShowAdvanced: false
    property var frozenDeviceOrder: []
    property var devices: []

    readonly property bool interactionLocked: interactiveDeviceKey !== ""

    function deviceKey(device) {
        return deviceKeyFn(device);
    }

    function applyFrozenOrder(devices) {
        const order = new Map();
        for (let i = 0; i < root.frozenDeviceOrder.length; ++i)
            order.set(root.frozenDeviceOrder[i], i);

        const items = (devices || []).slice();
        items.sort(function(a, b) {
            const aIndex = order.has(root.deviceKey(a)) ? order.get(root.deviceKey(a)) : Number.MAX_SAFE_INTEGER;
            const bIndex = order.has(root.deviceKey(b)) ? order.get(root.deviceKey(b)) : Number.MAX_SAFE_INTEGER;
            if (aIndex !== bIndex)
                return aIndex - bIndex;
            return 0;
        });

        return items;
    }

    function lockInteractionFor(device) {
        tracer.debug("lockInteractionFor", function() { return { deviceKey: root.deviceKey(device), wasLocked: root.interactionLocked }; });
        const key = root.deviceKey(device);
        if (!key)
            return;

        if (!root.interactionLocked)
            root.frozenDeviceOrder = root.devices.map(candidate => root.deviceKey(candidate));
        if (root.expandedDeviceKey !== key)
            root.expandedDeviceKey = "";

        if (root.interactiveDeviceKey !== key)
            root.interactiveShowAdvanced = false;

        root.interactiveDeviceKey = key;
    }

    function unlockInteraction() {
        tracer.info("unlockInteraction", function() { return {}; });
        root.interactiveDeviceKey = "";
        root.interactiveShowAdvanced = false;
        root.frozenDeviceOrder = [];
    }

    function detailsExpandedFor(device) {
        const key = root.deviceKey(device);
        return key !== "" && root.expandedDeviceKey === key;
    }

    function toggleDetailsFor(device) {
        const key = root.deviceKey(device);
        if (!key)
            return;
        if (root.interactionLocked && root.interactiveDeviceKey !== key)
            root.unlockInteraction();
        root.expandedDeviceKey = root.expandedDeviceKey === key ? "" : key;
    }

    function displayedDevices(devices) {
        return root.interactionLocked ? root.applyFrozenOrder(devices) : devices;
    }
}
