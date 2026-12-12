import QtQuick
import Phenix.Wayland

Item {
    function request(window, appId, callback) {
        ActivationBroker.request(window, appId, callback);
    }
}
