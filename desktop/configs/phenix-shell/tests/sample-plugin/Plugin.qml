import QtQuick
import Quickshell
import Quickshell.Io
import qs.kernel
import qs.utils

// A plugin from outside the shell's own folder, for the plugin check.
ShellPlugin {
    id: root

    surface: FloatingWindow {
        required property ScreenHost host
        screen: host.screen
        visible: false
        readonly property string greeting: "hello from " + host.screen.name
    }

    IpcHandler {
        target: IpcTargets.name("sample")
        function greet(): string { return Shell.anySurface(root.pluginId)?.greeting ?? ""; }
    }
}
