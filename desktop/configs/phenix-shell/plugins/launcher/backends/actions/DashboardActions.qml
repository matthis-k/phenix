import QtQml
import qs.services
import "../../logic/EvaluationProfiles.js" as EvalProfiles
import "../../../../services/domains" as Model

QtObject {
    required property Model.DashboardNavigation navigation

    readonly property var tracer: Logger.scope("backend.actions.dashboard", { category: "backend" })
    readonly property var prof: Profiler.scope("backend.actions.dashboard", { category: "backend" })

    function tabAction(tab) {
        return { service: "dashboard", tab: tab };
    }

    // Only providers that opt into a direct settings query register here.
    // These are navigation results, not radio or device controls.
    readonly property var directSettings: [
        { tab: "bluetooth", names: ["bluetooth", "bt"], label: qsTr("Bluetooth Settings") }
    ]

    function directSettingsMatch(query) {
        const text = String(query || "").trim().toLowerCase().replace(/\s+/g, " ");
        if (!text.endsWith(" settings")) return null;
        const subject = text.slice(0, -" settings".length);
        const page = directSettings.find(entry => entry.names.includes(subject));
        if (!page || !navigation.tabOrder.includes(page.tab)) return null;
        return { tab: page.tab, label: page.label, icon: navigation.navigationGlyph(page.tab),
            payload: tabAction(page.tab) };
    }

    function roots() {
        tracer.trace("roots", function() { return {}; });
        const tabs = navigation.tabOrder;
        return [{
            id: "dashboard",
            display: {
                title: qsTr("Dashboard"),
                icon: navigation.navigationGlyph("overview"),
                iconColor: navigation.byRole.overview.accent
            },
            match: {
                aliases: ["db", "dashboard"],
                evaluationProfile: EvalProfiles.groupProfile({ evidence: ["field-match", "semantic"] })
            },
            template: "flat-action-group",
            behavior: { filterChildren: true },
            action: tabAction("overview"),
            children: tabs.map(function(tab) {
                return {
                    id: tab,
                    display: {
                        title: navigation.searchLabel(tab),
                        icon: navigation.navigationGlyph(tab),
                        iconColor: navigation.byRole[tab]?.accent ?? Config.styling.text0
                    },
                    action: tabAction(tab)
                };
            })
        }];
    }
}
