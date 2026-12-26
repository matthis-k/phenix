import QtQml

QtObject {
    required property bool canUseRadio
    required property var resolveDevice
    required property var statusFor
    required property var requestConnect
    required property var requestPair

    function operationFor(device) {
        if (!canUseRadio || !device || device.blocked || device.connected || device.pairing)
            return null;
        const state = statusFor(device);
        if (state === "Connecting" || state === "Disconnecting")
            return null;
        return device.paired || device.bonded ? "connect" : "pair";
    }

    function execute(payload) {
        if (!payload || typeof payload.id !== "string")
            return false;
        // Re-check the live object: a stale Pair row must never turn into Cancel.
        const device = resolveDevice(payload.id);
        const expected = operationFor(device);
        if (!expected || payload.op !== expected)
            return false;
        return (expected === "connect" ? requestConnect(device) : requestPair(device)) !== false;
    }
}
