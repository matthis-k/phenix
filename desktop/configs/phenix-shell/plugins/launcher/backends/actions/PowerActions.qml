import QtQml
import qs.services
import "../../../../services/domains" as Model

QtObject {
    required property Model.EnergyDomain energy

    readonly property var tracer: Logger.scope("backend.actions.power", { category: "backend" })
    readonly property var prof: Profiler.scope("backend.actions.power", { category: "backend" })

    function roots(context) {
        tracer.trace("roots", function() { return {}; });
        return [{
            id: "power-profile",
            display: {
                title: qsTr("Power Mode"),
                subtitle: energy.profileLabel(energy.profile),
                icon: energy.profileIconName(energy.profile),
                iconColor: energy.profileColor(energy.profile)
            },
            match: {
                aliases: ["powermode", "power-mode", "profile", "power", "energy"]
            },
            interactions: {
                settings: {
                    label: qsTr("Power & Display"),
                    recipe: [["run-service", { service: "dashboard", tab: "energy" }]],
                    dismiss: "dismiss"
                }
            },
            control: {
                kind: "slider",
                target: "power-profile",
                from: 0,
                to: 2,
                step: 1,
                value: energy.profileIndex(energy.profile)
            },
            behavior: { filterable: true }
        }];
    }
}
