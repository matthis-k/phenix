import QtQuick
import QtTest
import ".." as Shell
import "../../style/Phenix/Style" as UI
import "../../style/Phenix/Style/Paint.js" as Paint

Item {
    id: scene
    width: 650
    height: 236

    UI.CatppuccinTones { id: dark; flavor: "mocha" }
    UI.CatppuccinTones { id: light; flavor: "latte" }
    readonly property color audioOverride: "#426fa8"

    UI.Surface {
        anchors.fill: parent
        fillRole: "window"
        tones: dark
        Text { x: 16; y: 14; text: "Shell palette · Mocha"; color: dark.text; font.bold: true }
        Shell.StyledSlider { id: outerSlider; x: 16; y: 63; width: 190; from: 0; to: 100; value: 55 }
        Shell.DashboardToggleSwitch { id: outerSwitch; x: 16; y: 111; checked: true }

        UI.Surface {
            id: local
            x: 228; y: 12; width: 406; height: 212
            tones: light

            Item {
                anchors.fill: parent
                Text { x: 16; y: 14; text: "Card override · Latte"; color: local.foreground; font.bold: true }

                UI.ValueSlider { id: portable; x: 16; y: 45; width: 214; from: 0; to: 100; value: 55; stepSize: 1 }
                Shell.LevelValueEntry { id: readout; x: 245; y: 45; width: 50; height: 32; slider: portable }
                Text { x: 302; y: 52; text: "Local default"; color: local.foreground }

                Shell.StyledSlider {
                    id: explicitAudio; x: 16; y: 86; width: 214
                    from: 0; to: 100; value: 66; accentColor: scene.audioOverride
                }
                Text { x: 245; y: 93; text: "Explicit audio accent"; color: local.foreground }

                Shell.StyledSlider { id: shellSlider; x: 16; y: 126; width: 214; from: 0; to: 100; value: 45 }
                Text { x: 245; y: 133; text: "Shell slider default"; color: local.foreground }

                Shell.DashboardToggleSwitch { id: localSwitch; x: 16; y: 165; checked: true }
                Shell.DashboardToggleSwitch { id: offSwitch; x: 84; y: 165; checked: false }
                Text { x: 151; y: 173; text: "Both switch states"; color: local.foreground }
            }
        }
    }

    TestCase {
        name: "LocalTrackPalette"
        when: windowShown
        function cleanup() {
            light.flavor = "latte";
            portable.value = 55;
            localSwitch.checked = true;
        }

        function test_portableAndShellSliderFollowLocalPalette() {
            compare(portable.activeTrackColor, light.accent);
            compare(portable.grooveColor, light.groove);
            compare(shellSlider.activeTrackColor, light.accent);
            compare(shellSlider.grooveColor, light.groove);
            compare(readout.ink, light.text);
            compare(outerSlider.activeTrackColor, dark.accent);
        }

        function test_explicitAudioAccentSurvivesPaletteChanges() {
            compare(explicitAudio.activeTrackColor, scene.audioOverride);
            light.flavor = "macchiato";
            compare(explicitAudio.grooveColor, light.groove);
            compare(explicitAudio.activeTrackColor, scene.audioOverride);
            compare(shellSlider.activeTrackColor, light.accent);
        }

        function test_recolorPreservesFocusAndValue() {
            portable.forceActiveFocus();
            light.flavor = "frappe";
            compare(portable.activeTrackColor, light.accent);
            compare(portable.value, 55);
            verify(portable.activeFocus);
            keyClick(Qt.Key_Right);
            compare(portable.value, 56);
        }

        function test_switchFocusWithPaleAccent() {
            localSwitch.accentColor = "#dee2eb";
            localSwitch.forceActiveFocus(Qt.TabFocusReason);
            verify(localSwitch.visualFocus);
            const ring = findChild(localSwitch, "switchFocusRing");
            verify(ring.border.width > 0);
            verify(Paint.contrast(ring.border.color, local.contentBackdrop) >= 3);
            keyClick(Qt.Key_Space);
            verify(!localSwitch.checked);
            verify(Paint.contrast(ring.border.color, local.contentBackdrop) >= 3);
            localSwitch.accentColor = Qt.binding(() => localSwitch.tones.accent);
        }

        function test_switchTrackAndThumb() {
            const onTrack = findChild(localSwitch, "switchTrack");
            const offTrack = findChild(offSwitch, "switchTrack");
            const onThumb = findChild(localSwitch, "switchThumb");
            const offThumb = findChild(offSwitch, "switchThumb");
            compare(onTrack.color, light.accent);
            compare(offTrack.color, light.groove);
            verify(Paint.contrast(onThumb.color, onTrack.color) >= 4.5);
            verify(Paint.contrast(offThumb.color, offTrack.color) >= 4.5);
            mouseClick(localSwitch, localSwitch.width / 2, localSwitch.height / 2);
            verify(!localSwitch.checked);
            compare(onTrack.color, light.groove);
            compare(findChild(outerSwitch, "switchTrack").color, dark.accent);
        }
    }
}
