import Quickshell.Io
import qs.kernel
import qs.utils

ShellPlugin {
    id: root

    surface: Window {
        required property ScreenHost host
        screen: host.screen
        launcher: host.surfaces.launcher ?? null
        dashboard: host.surfaces.dashboard ?? null
    }

    IpcHandler {
        target: IpcTargets.name("radial")
        function toggle() {
            const radial = Shell.anySurface(root.pluginId);
            if (radial?.visible) radial.close();
            else radial?.open();
        }
        // Coordinates are logical pixels local to the selected screen.
        function openAt(x: real, y: real) {
            if (Number.isFinite(x) && Number.isFinite(y))
                Shell.anySurface(root.pluginId)?.open(x, y);
        }
        function close() {
            for (const host of Shell.hosts)
                host.surfaces[root.pluginId]?.close();
        }
    }
}
