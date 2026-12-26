// Written by modules/shell-plugins.nix from the plugin list. To update the
// checked-in copy: cp "$(nix build --no-link --print-out-paths .#phenix-shell-config)/Plugins.qml" desktop/configs/phenix-shell/
import QtQml
import qs.kernel
import "plugins/wallpaper" as Wallpaper
import "plugins/bar" as Bar
import "plugins/dashboard" as Dashboard
import "plugins/windowPreview" as WindowPreview
import "plugins/radial" as Radial
import "plugins/launcher" as Launcher
import "plugins/network" as Network
import "plugins/vpn" as Vpn
import "plugins/bluetooth" as Bluetooth
import "plugins/audio" as Audio
import "plugins/notifications" as Notifications
import "plugins/power" as Power
import "plugins/stats" as Stats

QtObject {
    readonly property list<ShellPlugin> list: [
        Wallpaper.Plugin { pluginId: "wallpaper" },
        Bar.Plugin { pluginId: "bar" },
        Dashboard.Plugin { pluginId: "dashboard" },
        WindowPreview.Plugin { pluginId: "windowPreview" },
        Radial.Plugin { pluginId: "radial" },
        Launcher.Plugin { pluginId: "launcher" },
        Network.Plugin { pluginId: "network" },
        Vpn.Plugin { pluginId: "vpn" },
        Bluetooth.Plugin { pluginId: "bluetooth" },
        Audio.Plugin { pluginId: "audio" },
        Notifications.Plugin { pluginId: "notifications" },
        Power.Plugin { pluginId: "power" },
        Stats.Plugin { pluginId: "stats" }
    ]
}
