import QtQuick
import qs.kernel
import qs.services
import "." as Surface

Surface.Launcher {
    id: live

    features: ShellDomains
    actionExtensions: Shell.contributions("launcher.actions")
    dashboardNavigation: DashboardDomains
    sessionCommands: ShellSession
    applicationEntries: DesktopApplications.entries
    onApplicationRequested: (command, desktopId) =>
        DesktopActivation.launch(live.contentItem.Window.window, desktopId, command)
}
