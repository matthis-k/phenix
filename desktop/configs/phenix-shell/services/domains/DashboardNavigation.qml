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
            if (domains.features.notifications.hasCritical || (domains.features.energy.hasBattery && domains.features.energy.batteryPercent <= 10))
                return Config.styling.critical;
            if (domains.features.audio.muted || !domains.features.network.connected) return Config.styling.warning;
            return Config.styling.primaryAccent;
        }
    }

    readonly property var added: Array.from(features.added)
    readonly property var pages: [domains.features.network.wifi].concat(added.filter(feature => feature.page).map(feature => feature.domain),
        [domains.features.audio, domains.features.notifications, domains.features.energy, domains.features.stats, overview])
    readonly property var tabOrder: pages.map(domain => domain.page)
    readonly property var quickToggles: [domains.features.network.wifi].concat(domains.features.network.links,
        added.map(feature => feature.domain).filter(domain => domain instanceof ToggleDomain),
        [domains.features.notifications])
    readonly property var quickStatus: added.map(feature => feature.domain).filter(domain => !(domain instanceof ToggleDomain)).concat(
        [domains.features.energy, domains.features.stats])

    readonly property var byRole: {
        const roles = Object.create(null);
        for (const domain of pages.concat(domains.features.network.links, [domains.features.energy.brightness]))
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
