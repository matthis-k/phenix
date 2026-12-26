import QtQml

// The launcher's power mode slider. Fills "launcher.actions", see
// DesktopActionsBackend.
QtObject {
    id: root

    // An EnergyDomain, or a fixture with its state.
    required property var energy
    readonly property string service: "power"
    readonly property var controls: ["power-profile"]
    signal changed()
    property Connections observed: Connections {
        target: root.energy
        function onProfileChanged() { root.changed(); }
    }

    function execute(payload) { return energy.executePayload(payload); }

    function readControl(control) {
        return { value: energy.profileIndex(energy.profile), enabled: true,
            icon: energy.profileIconName(energy.profile), tint: energy.profileColor(energy.profile) };
    }
    function writeControl(control, value) { return energy.setProfile(energy.profileFromIndex(value)); }

    function roots(host) {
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
            interactions: host.pageInteractions(qsTr("Power & Display"), { service: "dashboard", tab: "energy" }),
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
