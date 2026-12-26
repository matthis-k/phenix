pragma Singleton

import QtQml
import Quickshell
import Quickshell.Hyprland
import Quickshell.Io
import qs.services
import qs.utils

// The kernel: it loads the listed plugins, gives each screen their surfaces and
// knows which screen has the focus. It names no plugin.
Singleton {
    id: root

    property list<ShellPlugin> plugins
    readonly property alias hosts: screens.instances

    Variants {
        id: screens
        delegate: ScreenHost {}
    }

    function start(list) {
        plugins = list;
        screens.model = Qt.binding(() => Quickshell.screens);
    }

    // The focused screen, or null while the compositor names none.
    function focusedHost() {
        return hosts.find(host => Hyprland.focusedMonitor
            && Hyprland.focusedMonitor === Hyprland.monitorFor(host.screen))
            ?? (TestMode.isActive ? hosts[0] ?? null : null);
    }

    // What all plugins put in a slot, in the order of the plugin list.
    function contributions(slot) {
        return plugins.reduce((all, plugin) => all.concat(plugin.slots[slot] ?? []), []);
    }

    function focusedSurface(id) {
        return focusedHost()?.surfaces[id] ?? null;
    }

    // For debugging and answers that need any screen.
    function anySurface(id) {
        return (focusedHost() ?? hosts[0])?.surfaces[id] ?? null;
    }

    IpcHandler {
        target: IpcTargets.name("shell")
        function plugins(): string {
            return JSON.stringify(root.plugins.map(plugin => plugin.pluginId));
        }
    }

    IpcHandler {
        target: IpcTargets.name("profiler")
        function handle(request: string): string {
            return JSON.stringify(ProfilerIpc.handle(JSON.parse(request)));
        }
    }

    IpcHandler {
        target: IpcTargets.name("logger")
        function handle(request: string): string {
            return JSON.stringify(LoggerIpc.handle(JSON.parse(request)));
        }
    }
}
