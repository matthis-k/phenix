import Quickshell.Io
import qs.kernel
import qs.utils

ShellPlugin {
    id: root

    surface: Window {
        id: bar
        required property ScreenHost host
        screen: host.screen
        shellScreenState: host.surfaces.dashboard ?? null

        IpcHandler {
            target: IpcTargets.name(`bar-${bar.host.screen.name}`)
            function open() { bar.open(); }
            function close() { bar.close(); }
            function toggle() { bar.toggle(); }
        }
    }

    IpcHandler {
        target: IpcTargets.name("bar")
        function open() { Shell.focusedSurface(root.pluginId)?.open(); }
        function close() { Shell.focusedSurface(root.pluginId)?.close(); }
        function toggle() { Shell.focusedSurface(root.pluginId)?.toggle(); }
    }
}
