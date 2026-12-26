pragma ComponentBehavior: Bound

import QtQuick
import qs.services
import "../../../services/domains" as Model

// A launcher-specific projection of an inline domain control. Flat and tree
// results share it while keeping their own focus and selection.
QtObject {
    id: viewModel

    required property Model.AudioDomain audio
    required property Model.EnergyDomain energy

    property var control: null
    property bool fallbackChecked: false
    // Older tree entries also encode mute as target "pipewire".
    property bool acceptsLegacyMute: false
    property string fallbackIcon: ""
    property var fallbackTint

    readonly property bool isSlider: control?.kind === "slider"
    readonly property bool isAudio: viewModel.audio.isAudioControl(control)
    readonly property bool isPower: control?.target === "power-profile"
    readonly property bool isBrightness: control?.target === "brightness"
    readonly property var audioNode: viewModel.audio.nodeForControl(control)
    readonly property bool audioAvailable: !!audioNode?.audio

    readonly property bool checked: {
        const muteTarget = control?.target === "pipewire-mute"
            || (acceptsLegacyMute && control?.target === "pipewire");
        if (muteTarget && audioAvailable && (acceptsLegacyMute || control.kind === "switch"))
            return audioNode.audio.muted === true;
        return fallbackChecked;
    }

    readonly property real value: {
        if (!isSlider) return 0;
        if (isBrightness) return viewModel.energy.brightness.value;
        if (isPower) return viewModel.energy.profileIndex(viewModel.energy.profile);
        if (isAudio && audioAvailable) return Math.round((audioNode.audio.volume || 0) * 100);
        return control.value || 0;
    }

    readonly property bool enabled: {
        if (!isSlider) return false;
        if (isBrightness) return viewModel.energy.brightness.available;
        if (isPower) return true;
        return audioAvailable;
    }

    readonly property color audioTint: viewModel.audio.levelColor(audioAvailable, !!audioNode?.audio?.muted, value)
    readonly property color sliderTint: {
        if (isAudio) return audioTint;
        if (isBrightness) return viewModel.energy.brightness.accent;
        return Config.colors.blue;
    }
    readonly property string icon: {
        if (isPower) return viewModel.energy.profileIconName(viewModel.energy.profile);
        if (isAudio && (acceptsLegacyMute ? !!audioNode : audioAvailable))
            return viewModel.audio.nodeIcon(audioNode);
        return fallbackIcon;
    }
    readonly property var tint: {
        if (isPower) return viewModel.energy.profileColor(viewModel.energy.profile);
        if (isAudio && audioAvailable) return audioTint;
        return fallbackTint;
    }

    function requestValue(nextValue) {
        if (!enabled) return;
        if (isBrightness) {
            viewModel.energy.brightness.valueModified(nextValue);
        } else if (isPower) {
            viewModel.energy.setProfile(viewModel.energy.profileFromIndex(nextValue));
        } else if (isAudio) {
            viewModel.audio.setVolumeById(control.nodeId, nextValue);
        }
    }
}
