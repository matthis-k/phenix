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
                    match: { aliases: [tab] },
                    action: tabAction(tab)
                };
            })
        }];
    }
}
