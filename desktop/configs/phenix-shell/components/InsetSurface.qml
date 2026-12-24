import qs.services

PanelSurface {
    // Opt into the body layout's card silhouette rather than specifying any
    // corner radius at the content site. Not used for independent controls.
    cornerOf: parent?.cornerContext ?? null
    contentInset: Config.spacing.textPair
}
