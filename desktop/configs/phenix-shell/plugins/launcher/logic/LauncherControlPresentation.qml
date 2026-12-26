pragma ComponentBehavior: Bound

import QtQuick
import qs.services

// The state of a result's inline slider or switch, live from the plugin that owns
// it. Flat and tree results share it while keeping their own focus and selection.
QtObject {
    id: viewModel

    // DesktopActionsBackend.extensions.
    required property var extensions
    property var control: null
    property bool fallbackChecked: false
    property string fallbackIcon: ""
    property var fallbackTint

    readonly property var owner: control
        ? Array.from(extensions).find(extension => extension.controls?.includes(control.target)) ?? null : null
    readonly property var state: owner?.readControl(control) ?? null
    readonly property bool isSlider: control?.kind === "slider"
    readonly property bool isPower: control?.target === "power-profile"
    readonly property bool enabled: isSlider && state?.enabled === true
    readonly property bool muted: state?.muted === true
    readonly property bool checked: state?.enabled && state.muted !== undefined ? muted : fallbackChecked
    readonly property real value: !isSlider ? 0 : enabled ? state.value : control.value || 0
    readonly property color sliderTint: state?.sliderTint ?? Config.colors.blue
    readonly property string icon: state?.icon ?? fallbackIcon
    readonly property var tint: state?.tint ?? fallbackTint

    function requestValue(nextValue) {
        if (enabled) owner.writeControl(control, nextValue);
    }
}
