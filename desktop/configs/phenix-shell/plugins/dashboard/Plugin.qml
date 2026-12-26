import Quickshell.Io
import qs.kernel
import qs.utils

ShellPlugin {
    id: root

    surface: DashboardSurface {}

    IpcHandler {
        target: IpcTargets.name("dashboard")
        function open(tab: string) {
            Shell.focusedSurface(root.pluginId)?.openDashboard(tab);
        }
        function close() {
            Shell.focusedSurface(root.pluginId)?.closeDashboard();
        }
        function layout(): string {
            return JSON.stringify(Shell.hosts.map(host => host.surfaces[root.pluginId].layoutReport()));
        }
    }
}
