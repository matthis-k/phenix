import QtQuick
import qs.services

// Navigation catalogue, not a feature service. Overview composes these records.
QtObject {
    id: domains
    required property FeatureSet features

    readonly property DashboardDomain overview: DashboardDomain {
        role: "overview"
        label: qsTr("Quick Settings")
        glyph: "view-grid-symbolic"
        accent: {
            const alert = Math.max(0, ...domains.pages.filter(page => page !== domains.overview).map(domain => domain.alert));
            return alert > 1 ? Config.styling.critical : alert ? Config.styling.warning : Config.styling.primaryAccent;
        }
    }

    readonly property var pages: Array.from(features.added).map(feature => feature.domain).concat([overview])
    readonly property var tabOrder: pages.map(domain => domain.page)
    readonly property var tiles: [].concat(...Array.from(features.added).map(feature => feature.tiles))
    readonly property var quickToggles: tiles.filter(domain => domain instanceof ToggleDomain)
    // Levels such as the volume are on the overview as sliders.
    readonly property var quickStatus: tiles.filter(domain => !(domain instanceof ToggleDomain || domain instanceof LevelDomain))

    readonly property var byRole: {
        const roles = Object.create(null);
        for (const domain of tiles.concat(pages))
            roles[domain.role] = domain;
        return roles;
    }
    function navigationGlyph(tab) { return byRole[tab]?.pageGlyph || "view-grid-symbolic"; }
    function searchLabel(tab) { return byRole[tab]?.searchLabel ?? tab; }
}
