import QtQuick
import qs.services

// Navigation catalogue, not a feature service. Overview composes these records.
QtObject {
    id: domains
    required property FeatureSet features

    readonly property DashboardDomain overview: DashboardDomain {
        role: "overview"
        label: qsTr("Quick Settings")
        accent: {
            const alert = Math.max(domains.features.network.connected ? 0 : 1, ...domains.added.map(domain => domain.alert));
            return alert > 1 ? Config.styling.critical : alert ? Config.styling.warning : Config.styling.primaryAccent;
        }
    }

    readonly property var added: Array.from(features.added).map(feature => feature.domain)
    readonly property var pages: [domains.features.network.wifi].concat(added, [overview])
    readonly property var tabOrder: pages.map(domain => domain.page)
    // Levels such as the volume are on the overview as sliders.
    readonly property var quickToggles: [domains.features.network.wifi].concat(domains.features.network.links,
        added.filter(domain => domain instanceof ToggleDomain))
    readonly property var quickStatus: added.filter(domain => !(domain instanceof ToggleDomain || domain instanceof LevelDomain))

    readonly property var byRole: {
        const roles = Object.create(null);
        for (const domain of pages.concat(domains.features.network.links))
            roles[domain.role] = domain;
        return roles;
    }
    function navigationGlyph(tab) {
        if (tab === domains.features.network.wifi.page) return domains.features.network.iconName;
        return byRole[tab]?.glyph || "view-grid-symbolic";
    }

    function searchLabel(tab) {
        return tab === domains.features.network.wifi.page ? domains.features.network.wifi.label : tab;
    }
}
