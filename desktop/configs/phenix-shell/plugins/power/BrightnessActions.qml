import QtQml
import qs.services

// The launcher's brightness slider and "brightness <percent>". Fills
// "launcher.actions", see DesktopActionsBackend.
QtObject {
    id: root

    // EnergyDomain.brightness, or a fixture with its state.
    required property var brightness
    readonly property string service: "brightness"
    readonly property var controls: ["brightness"]
    signal changed()

    function execute(payload) { return brightness.available !== false && brightness.executePayload(payload); }

    function readControl(control) {
        return { value: brightness.percent, enabled: brightness.available !== false, sliderTint: brightness.accent };
    }
    function writeControl(control, value) { return brightness.setPercent(value); }

    function scopeRoot(query, context, host) {
        const match = /^brightness (\d{1,3})\s*%?$/.exec(host.queryText(query));
        const value = match ? Number(match[1]) : 101;
        if (value > 100) return null;
        const available = brightness.available;
        return host.intentRoot([{ id: "brightness.set", title: qsTr("Set brightness to %1%").arg(value),
            icon: "display-brightness-symbolic", accent: available ? "primaryAccent" : "text2",
            exactSystemIntent: true, explicitSelection: !available,
            subtitle: available ? "" : qsTr("Backlight unavailable"), actionLabel: qsTr("Set brightness"),
            payload: available ? { service: "brightness", op: "set", value } : null }], query, context);
    }

    function roots(host) {
        return [{
            id: "brightness",
            display: {
                title: qsTr("Brightness"),
                subtitle: root.brightness.available ? qsTr("Screen brightness") : qsTr("Backlight unavailable"),
                icon: "display-brightness-symbolic",
                iconColor: root.brightness.accent
            },
            match: {
                aliases: ["brightness", "backlight", "screen"],
                evaluationProfile: host.profiles.group()
            },
            template: "flat-action-group",
            behavior: { filterChildren: true },
            children: [{
                id: "brightness-volume",
                display: {
                    title: qsTr("Brightness"),
                    subtitle: root.brightness.available ? (root.brightness.value + "%") : qsTr("Unavailable"),
                    icon: "display-brightness-symbolic",
                    iconColor: root.brightness.accent
                },
                match: {
                    aliases: ["brightness", "level", "slider"],
                    fields: { subtitle: false }
                },
                control: {
                    kind: "slider",
                    target: "brightness",
                    from: 0,
                    to: 100,
                    step: 5,
                    value: root.brightness.value
                }
            }]
        }];
    }
}
