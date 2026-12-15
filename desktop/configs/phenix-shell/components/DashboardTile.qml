import qs.services

PanelSurface {
    property bool compactLayout: false

    contentInset: Config.spacing.tileInset(compactLayout)
    implicitHeight: Config.spacing.tileHeight(Config.controlMetrics.hitHeight, compactLayout)
}
