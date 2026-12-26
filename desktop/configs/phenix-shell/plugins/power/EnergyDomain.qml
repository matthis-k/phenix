pragma ComponentBehavior: Bound

import QtQuick
import qs.services
import "../../services/domains" as Model

DashboardDomain {
    id: energy

    required property QtObject powerBackend
    required property QtObject brightnessBackend
    required property QtObject keyboardBacklightBackend
    required property QtObject historyBackend
    role: "energy"
    label: qsTr("Power")
    pageTitle: qsTr("Power & Display")
    glyph: energy.powerBackend.iconName
    alert: hasBattery && batteryPercent <= 10 ? 2 : 0
    readonly property bool hasBattery: energy.powerBackend.hasBattery
    pageSubtitle: hasBattery || brightness.available || keyboardBacklight.available
        ? "" : qsTr("No battery or display controls available")
    fallbackGlyph: "battery-symbolic"
    accent: energy.powerBackend.hasBattery ? energy.powerBackend.iconColor : Config.styling.text1
    status: {
        const profile = energy.powerBackend.profileLabel(energy.powerBackend.profile);
        if (!energy.powerBackend.hasBattery) return profile;
        return qsTr("%1% · %2").arg(energy.powerBackend.batteryPercent).arg(profile);
    }

    readonly property Model.LevelDomain brightness: Model.LevelDomain {
        role: "brightness"
        page: energy.page
        label: qsTr("Brightness")
        glyph: energy.brightnessBackend.iconName
        fallbackGlyph: "display-brightness-symbolic"
        accent: energy.brightnessBackend.iconColor
        available: energy.brightnessBackend.available
        value: energy.brightnessBackend.percent
        onValueModified: value => setPercent(value)
        readonly property real percent: value
        function setPercent(percent) { return energy.brightnessBackend.setPercent(percent); }
        function executePayload(payload) { return energy.brightnessBackend.executePayload(payload); }
    }
    readonly property Model.LevelDomain keyboardBacklight: Model.LevelDomain {
        role: "keyboard-backlight"
        page: energy.page
        label: qsTr("Keyboard backlight")
        glyph: energy.keyboardBacklightBackend.iconName
        fallbackGlyph: "keyboard-brightness-symbolic"
        accent: energy.keyboardBacklightBackend.iconColor
        available: energy.keyboardBacklightBackend.available
        value: energy.keyboardBacklightBackend.value
        commitOnRelease: true
        onValueModified: value => setValue(value)
        readonly property int maximum: Math.max(1, energy.keyboardBacklightBackend.maxValue)
        readonly property bool toggle: energy.keyboardBacklightBackend.isToggle
        function setValue(value) { return energy.keyboardBacklightBackend.setValue(value); }
        function setEnabled(enabled) { return energy.keyboardBacklightBackend.setEnabled(enabled); }
    }
    readonly property color batteryAccent: energy.powerBackend.iconColor
    readonly property int profile: energy.powerBackend.profile
    readonly property var profiles: energy.powerBackend.profiles
    function profileLabel(profile) { return energy.powerBackend.profileLabel(profile); }
    function profileIconName(profile) { return energy.powerBackend.profileIconName(profile); }
    function profileColor(profile) { return energy.powerBackend.profileColor(profile); }
    function profileIndex(profile) { return energy.powerBackend.profileIndex(profile); }
    function profileFromIndex(index) { return energy.powerBackend.profileFromIndex(index); }
    function setProfile(profile) { return energy.powerBackend.setProfile(profile); }
    function executePayload(payload) { return energy.powerBackend.executePayload(payload); }
    readonly property real batteryPercent: energy.powerBackend.batteryPercent
    readonly property bool charging: energy.powerBackend.charging
    readonly property bool onBattery: energy.powerBackend.onBattery
    readonly property int timeToFull: energy.powerBackend.timeToFull
    readonly property int timeToEmpty: energy.powerBackend.timeToEmpty
    function formatDuration(seconds, prefix) { return energy.powerBackend.formatDuration(seconds, prefix); }

    readonly property string batteryDetail: {
        if (!hasBattery) return "";
        if (charging) return compactDuration(timeToFull, qsTr("Full in "));
        if (onBattery) return compactDuration(timeToEmpty, qsTr("Empty in "));
        return "";
    }

    function compactDuration(seconds, prefix) {
        if (seconds <= 0) return "";
        return `${prefix}${Math.floor(seconds / 3600)}h${Math.floor(seconds / 60) % 60}m`;
    }

    function batteryHistory() {
        const _ = energy.historyBackend.graphRevision;
        return energy.historyBackend.calculateBatteryGraphSeries();
    }

    readonly property string chargeState: {
        if (charging) return formatDuration(timeToFull, qsTr("Full in ")) || qsTr("Charging");
        if (onBattery) return formatDuration(timeToEmpty, qsTr("Empty in ")) || qsTr("On battery");
        return qsTr("Plugged in");
    }
    readonly property string hoverStatus: qsTr("%1% · %2").arg(batteryPercent).arg(chargeState)
        + "\n" + profileLabel(profile)
}
