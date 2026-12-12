pragma Singleton

import QtQuick
import Quickshell

Singleton {
    function request(window, desktopId, callback) {
        if (!window || !window.visible || !provider.item) {
            callback("");
            return;
        }
        provider.item.request(window, String(desktopId || "").replace(/\.desktop$/, ""), callback);
    }

    function launch(window, desktopId, command) {
        request(window, desktopId, token => {
            Quickshell.execDetached({
                command: command,
                environment: { "XDG_ACTIVATION_TOKEN": token || null }
            });
        });
    }

    Loader {
        id: provider
        active: Quickshell.env("PHENIX_WAYLAND_ACTIVATION") === "1"
        source: "NativeDesktopActivation.qml"
    }
}
