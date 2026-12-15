import QtQuick
import Quickshell.Io
import "../style/Phenix/Style" as SharedStyle

QtObject {
    id: theme

    // Read-only machine defaults shared by the shell, greeter, and locker.
    // The greeter never reads per-user overrides.
    readonly property int unit: 4
    readonly property string density: state.density === "compact" || state.density === "roomy" ? state.density : "standard"
    readonly property int controlHeight: Math.max(24, Math.min(36, unit * Math.round(state.controlHeight / unit)))
    readonly property int radius: Math.max(0, Math.min(32, unit * Math.round(state.radius / unit)))
    readonly property SharedStyle.LayoutMetrics layout: SharedStyle.LayoutMetrics {
        unit: theme.unit
        density: theme.density
    }
    readonly property int sectionGap: layout.sectionGap
    readonly property int panelInset: layout.panelInset
    readonly property int authControlHeight: Math.max(44, controlHeight + layout.md)

    readonly property SharedStyle.Tones controlTones: SharedStyle.Tones {
        backdrop: theme.crust
        window: theme.mantle
        card: theme.base
        control: theme.surface0
        border: theme.surface1
        groove: theme.surface2
        text: theme.text
        mutedText: theme.subtext1
        accent: theme.blue
        onAccent: theme.crust
        paletteColors: ({
            rosewater: theme.rosewater,
            flamingo: theme.flamingo,
            pink: theme.pink,
            mauve: theme.mauve,
            red: theme.red,
            maroon: theme.maroon,
            peach: theme.peach,
            yellow: theme.yellow,
            green: theme.green,
            teal: theme.teal,
            sky: theme.sky,
            sapphire: theme.sapphire,
            blue: theme.blue,
            lavender: theme.lavender,
            text: theme.text,
            subtext1: theme.subtext1,
            subtext0: theme.subtext0,
            overlay2: theme.overlay2,
            overlay1: theme.overlay1,
            overlay0: theme.overlay0,
            surface2: theme.surface2,
            surface1: theme.surface1,
            surface0: theme.surface0,
            base: theme.base,
            mantle: theme.mantle,
            crust: theme.crust
        })
    }

    readonly property var reader: FileView {
        path: "/etc/xdg/phenix/theme.json"
        printErrors: false
        JsonAdapter {
            id: state
            property string density: "standard"
            property int controlHeight: 28
            property int radius: 12
            property color rosewater: "#f5e0dc"
            property color flamingo: "#f2cdcd"
            property color pink: "#f5c2e7"
            property color mauve: "#cba6f7"
            property color red: "#f38ba8"
            property color maroon: "#eba0ac"
            property color peach: "#fab387"
            property color yellow: "#f9e2af"
            property color green: "#a6e3a1"
            property color teal: "#94e2d5"
            property color sky: "#89dceb"
            property color sapphire: "#74c7ec"
            property color blue: "#89b4fa"
            property color lavender: "#b4befe"
            property color text: "#cdd6f4"
            property color subtext1: "#bac2de"
            property color subtext0: "#a6adc8"
            property color overlay2: "#9399b2"
            property color overlay1: "#7f849c"
            property color overlay0: "#6c7086"
            property color surface2: "#585b70"
            property color surface1: "#45475a"
            property color surface0: "#313244"
            property color base: "#1e1e2e"
            property color mantle: "#181825"
            property color crust: "#11111b"
        }
    }

    readonly property color rosewater: state.rosewater
    readonly property color flamingo: state.flamingo
    readonly property color pink: state.pink
    readonly property color mauve: state.mauve
    readonly property color red: state.red
    readonly property color maroon: state.maroon
    readonly property color peach: state.peach
    readonly property color yellow: state.yellow
    readonly property color green: state.green
    readonly property color teal: state.teal
    readonly property color sky: state.sky
    readonly property color sapphire: state.sapphire
    readonly property color blue: state.blue
    readonly property color lavender: state.lavender
    readonly property color text: state.text
    readonly property color subtext1: state.subtext1
    readonly property color subtext0: state.subtext0
    readonly property color overlay2: state.overlay2
    readonly property color overlay1: state.overlay1
    readonly property color overlay0: state.overlay0
    readonly property color surface2: state.surface2
    readonly property color surface1: state.surface1
    readonly property color surface0: state.surface0
    readonly property color base: state.base
    readonly property color mantle: state.mantle
    readonly property color crust: state.crust
}
