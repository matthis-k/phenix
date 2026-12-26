import QtQuick
import QtTest
import "../../../services/bluetooth" as Bluetooth

TestCase {
    id: test
    name: "BluetoothLauncherOperations"
    property var device: null
    property var events: []
    Bluetooth.BluetoothLauncherOperations {
        id: actions
        canUseRadio: true
        resolveDevice: id => test.device?.id === id ? test.device : null
        statusFor: device => device.status || "Disconnected"
        requestConnect: device => { test.events = test.events.concat([["connect", device.id]]); }
        requestPair: device => { test.events = test.events.concat([["pair", device.id]]); }
    }

    function init() {
        device = {id:"mx"};
        events = [];
        actions.canUseRadio = true;
    }

    function test_requested_action_uses_same_eligibility_as_the_view() {
        compare(actions.operationFor(device), "pair");
        verify(actions.execute({op:"pair",id:"mx"}));
        device = {id:"mx",bonded:true};
        compare(actions.operationFor(device), "connect");
        verify(actions.execute({op:"connect",id:"mx"}));
        compare(events, [["pair","mx"],["connect","mx"]]);
    }

    function test_stale_pair_never_cancels_or_connects() {
        for (const replacement of [
            {id:"mx",pairing:true}, {id:"mx",paired:true}, {id:"mx",blocked:true},
            {id:"mx",connected:true}, {id:"mx",status:"Connecting"},
            {id:"mx",status:"Disconnecting"}, {id:"other"}, null
        ]) {
            device = replacement;
            verify(!actions.execute({op:"pair",id:"mx"}));
        }
        device = {id:"mx",paired:true};
        actions.canUseRadio = false;
        verify(!actions.execute({op:"connect",id:"mx"}));
        compare(events, []);
    }
}
