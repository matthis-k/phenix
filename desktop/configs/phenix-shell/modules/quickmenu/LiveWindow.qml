import qs.services
import "." as Dashboard

Dashboard.Window {
    id: root
    features: ShellDomains
    dashboardMode: DashboardPresentation
    sessionState: ShellSession.presentation
    onSessionOperationRequested: operation => ShellSession.execute(operation)
}
