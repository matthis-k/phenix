import QtQuick
import QtTest
import Phenix.Style 1.0 as UI

Item {
    width: 400
    height: 300

    UI.Tones { id: machineColors; accent: "#cba6f7"; border: "#b0b0b0"; mutedText: "#a6adc8" }
    UI.MotionPalette { id: motion; reducedMotion: true }
    UI.ThemeBinding {
        id: profile
        tones: machineColors
        motion: motion
        radius: 12
        unit: 4
        controlHeight: 28
        density: "compact"
    }
    property bool hasMedia: false

    UI.AuthSidebar {
        id: sidebar
        timeText: "16:42"
        dateText: "Sunday, 14 December 2026"
        heading: "Sign in"
        media: [
            Item {
                id: mediaCard
                implicitHeight: 44
                visible: hasMedia
            }
        ]
        fields: [
            UI.PasswordField {
                id: password
                width: 200
                placeholderText: "Password"
            }
        ]
    }
    UI.ValueSlider { id: level; width: 180; y: 180 }
    UI.ActionRow { id: action; text: "Network"; y: 240; width: 180 }

    TestCase {
        name: "DesktopThemeBinding"
        when: windowShown
        function test_optionalMediaCanAppearAndDisappear() {
            tryCompare(mediaCard.parent, "implicitHeight", 0)
            verify(!mediaCard.visible)
            hasMedia = true
            tryCompare(mediaCard, "visible", true)
            tryCompare(mediaCard.parent, "implicitHeight", 44)
            hasMedia = false
            tryCompare(mediaCard.parent, "implicitHeight", 0)
        }
        function test_oneProfileDrivesFormsAndShellControls() {
            compare(sidebar.radius, 0)
            compare(password.theme.blue, machineColors.accent)
            compare(password.background.radius, 8)
            compare(password.implicitHeight, 44)
            compare(level.accentColor, machineColors.accent)
            compare(level.outerRadius, 12)
            compare(action.tones, machineColors)
            compare(UI.PhenixConfig.layout.sectionInset, 4)
            compare(UI.PhenixConfig.motion.duration(UI.MotionPalette.Enter), 0)

            profile.radius = 0
            profile.density = "roomy"
            profile.controlHeight = 32
            machineColors.accent = "#a6e3a1"
            motion.reducedMotion = false
            compare(password.theme.blue, machineColors.accent)
            compare(password.background.radius, 0)
            compare(level.outerRadius, 0)
            compare(action.minimumTarget, 32)
            compare(sidebar.radius, 0)
            compare(UI.PhenixConfig.layout.sectionInset, 12)
            verify(UI.PhenixConfig.motion.duration(UI.MotionPalette.Enter) > 0)
        }
    }
}
