import QtQml
import qs.services
import "../../logic/EvaluationProfiles.js" as EvalProfiles

QtObject {
    readonly property var tracer: Logger.scope("backend.actions.screenshot", { category: "backend" })
    readonly property var prof: Profiler.scope("backend.actions.screenshot", { category: "backend" })

    required property var choices

    function roots(context) {
        tracer.trace("roots", function() { return {}; });
        return [{
            id: "screenshot",
            display: {
                title: qsTr("Screenshot"),
                icon: "camera-photo-symbolic",
                iconColor: Config.styling.secondaryAccent
            },
            match: {
                aliases: ["ss", "screenshot"],
                evaluationProfile: EvalProfiles.groupProfile({ evidence: ["field-match", "semantic"] })
            },
            replaceQuery: "screenshot ",
            action: { replaceQuery: "screenshot " },
            template: "flat-action-group",
            behavior: { filterChildren: true },
            children: choices.map(choice => ({
                id: choice.localId,
                display: { title: choice.title, subtitle: choice.subtitle, icon: choice.icon,
                    iconColor: Config.styling[choice.accent] },
                match: { aliases: choice.aliases },
                action: { service: "screenshot", op: choice.localId }
            }))
        }];
    }
}
