import qs.components

OverviewLevel {
    id: root
    property var page
    compactLayout: page?.compactLayout ?? false
    navigationAvailable: !!page?.screenState
    onOpenRequested: tab => page.openDetails(tab)
    onValueRequested: value => domain.valueModified(value)
}
