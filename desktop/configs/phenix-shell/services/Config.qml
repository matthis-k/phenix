pragma Singleton
import QtQml
import "../components/StyleSelection.js" as Styles
import QtQuick
import "../style/Phenix/Style" as SharedStyle
import QtCore
import Quickshell
import Quickshell.Io
import qs.services

Singleton {
    readonly property var tracer: Logger.scope("service.config", { category: "service" })
    readonly property var prof: Profiler.scope("service.config", { category: "service" })
    id: root

    PhenixTheme { id: sharedTheme }

    readonly property SharedStyle.Tones controlTones: SharedStyle.Tones {
        backdrop: root.styling.bg0
        window: root.styling.bg1
        card: root.styling.bg2
        control: root.styling.bg3
        groove: root.styling.bg5
        accent: root.styling.primaryAccent
        paletteColors: root.paletteColors
        text: root.styling.text0
    }

    SharedStyle.ThemeBinding {
        tones: root.controlTones
        motion: root.motion.palette
        radius: root.controlMetrics.outerRadius
        controlHeight: root.controlMetrics.hitHeight
        unit: sharedTheme.unit
        density: styleState.density
    }

    readonly property QtObject controlTheme: QtObject {
        readonly property int unit: root.spacing.unit
        readonly property int radius: root.controlMetrics.outerRadius
        readonly property int controlHeight: root.controlMetrics.hitHeight
        readonly property color text: root.styling.text0
        readonly property color subtext1: root.styling.text2
        readonly property color blue: root.styling.primaryAccent
        readonly property color crust: root.styling.textOnAccent
        readonly property color base: root.styling.bg2
        readonly property color surface0: root.styling.bg3
        readonly property color surface1: root.styling.bg4
    }

    function colorWithOpacity(colorValue, alpha) {
        const hex = (colorValue && colorValue.toString) ? colorValue.toString() : "#000000";
        if (!hex || hex[0] !== "#")
            return Qt.rgba(0, 0, 0, alpha);

        let channelString = hex.slice(1);
        if (channelString.length === 3) {
            channelString = channelString.split("").map(function(part) { return part + part; }).join("");
        } else if (channelString.length === 8) {
            channelString = channelString.slice(2);
        }

        if (channelString.length !== 6)
            return Qt.rgba(0, 0, 0, alpha);

        const r = parseInt(channelString.slice(0, 2), 16) / 255;
        const g = parseInt(channelString.slice(2, 4), 16) / 255;
        const b = parseInt(channelString.slice(4, 6), 16) / 255;

        if ([r, g, b].some(component => isNaN(component)))
            return Qt.rgba(0, 0, 0, alpha);

        return Qt.rgba(r, g, b, alpha);
    }

    FileView {
        id: paletteFile
        path: StandardPaths.writableLocation(StandardPaths.ConfigLocation) + "/quickshell/catppuccin-palette.json"
        watchChanges: true
        onFileChanged: reload()

        JsonAdapter {
            property string rosewater: sharedTheme.rosewater.toString()
            property string flamingo: sharedTheme.flamingo.toString()
            property string pink: sharedTheme.pink.toString()
            property string mauve: sharedTheme.mauve.toString()
            property string red: sharedTheme.red.toString()
            property string maroon: sharedTheme.maroon.toString()
            property string peach: sharedTheme.peach.toString()
            property string yellow: sharedTheme.yellow.toString()
            property string green: sharedTheme.green.toString()
            property string teal: sharedTheme.teal.toString()
            property string sky: sharedTheme.sky.toString()
            property string sapphire: sharedTheme.sapphire.toString()
            property string blue: sharedTheme.blue.toString()
            property string lavender: sharedTheme.lavender.toString()
            property string text: sharedTheme.text.toString()
            property string subtext1: sharedTheme.subtext1.toString()
            property string subtext0: sharedTheme.subtext0.toString()
            property string overlay2: sharedTheme.overlay2.toString()
            property string overlay1: sharedTheme.overlay1.toString()
            property string overlay0: sharedTheme.overlay0.toString()
            property string surface2: sharedTheme.surface2.toString()
            property string surface1: sharedTheme.surface1.toString()
            property string surface0: sharedTheme.surface0.toString()
            property string base: sharedTheme.base.toString()
            property string mantle: sharedTheme.mantle.toString()
            property string crust: sharedTheme.crust.toString()
        }
    }

    readonly property var paletteColors: {
        const adapter = paletteFile.adapter;
        if (!adapter) return {};
        return {
            "rosewater": adapter.rosewater,
            "flamingo": adapter.flamingo,
            "pink": adapter.pink,
            "mauve": adapter.mauve,
            "red": adapter.red,
            "maroon": adapter.maroon,
            "peach": adapter.peach,
            "yellow": adapter.yellow,
            "green": adapter.green,
            "teal": adapter.teal,
            "sky": adapter.sky,
            "sapphire": adapter.sapphire,
            "blue": adapter.blue,
            "lavender": adapter.lavender,
            "text": adapter.text,
            "subtext1": adapter.subtext1,
            "subtext0": adapter.subtext0,
            "overlay2": adapter.overlay2,
            "overlay1": adapter.overlay1,
            "overlay0": adapter.overlay0,
            "surface2": adapter.surface2,
            "surface1": adapter.surface1,
            "surface0": adapter.surface0,
            "base": adapter.base,
            "mantle": adapter.mantle,
            "crust": adapter.crust,
        };
    }

    readonly property SharedStyle.LayoutMetrics spacing: SharedStyle.PhenixConfig.layout

    // Geometry shared by native controls. The hit box is larger than
    // the painted track, so a change in shape does not shrink the target.
    readonly property QtObject controlMetrics: QtObject {
        readonly property int hitHeight: Math.max(24, Math.min(36, 4 * Math.round(styleState.controlHeight / 4)))
        readonly property real padding: 0
        readonly property real switchTrackHeight: spacing.switchTrackHeight(hitHeight)
        readonly property real sliderBodyHeight: spacing.sliderBodyHeight(hitHeight)
        readonly property int sliderNaturalLength: spacing.sliderNaturalLength
        readonly property int sliderMaximumLength: spacing.sliderMaximumLength
        readonly property real trackGap: spacing.unit
        readonly property real markerWidth: spacing.unit
        readonly property real outerRadius: 4 * Math.round(Math.max(0, styleState.radius) / 4)
        readonly property real innerRadius: outerRadius / 3
        readonly property real markerRadius: outerRadius / 4
        // Preserve the full clickable width independently of the shorter track.
        readonly property int switchHitWidth: Math.min(56, hitHeight * 2)
        readonly property real thinTrackHeight: spacing.unit
        readonly property real thinTrackRadius: Math.min(outerRadius, thinTrackHeight / 2)
    }

    PersistentProperties {
        id: colorsObj
        reloadableId: "persistentColors"

        property color rosewater: root.paletteColors.rosewater || sharedTheme.rosewater
        property color flamingo: root.paletteColors.flamingo || sharedTheme.flamingo
        property color pink: root.paletteColors.pink || sharedTheme.pink
        property color mauve: root.paletteColors.mauve || sharedTheme.mauve
        property color red: root.paletteColors.red || sharedTheme.red
        property color maroon: root.paletteColors.maroon || sharedTheme.maroon
        property color peach: root.paletteColors.peach || sharedTheme.peach
        property color yellow: root.paletteColors.yellow || sharedTheme.yellow
        property color green: root.paletteColors.green || sharedTheme.green
        property color teal: root.paletteColors.teal || sharedTheme.teal
        property color sky: root.paletteColors.sky || sharedTheme.sky
        property color sapphire: root.paletteColors.sapphire || sharedTheme.sapphire
        property color blue: root.paletteColors.blue || sharedTheme.blue
        property color lavender: root.paletteColors.lavender || sharedTheme.lavender

        property color text: root.paletteColors.text || sharedTheme.text
        property color subtext1: root.paletteColors.subtext1 || sharedTheme.subtext1
        property color subtext0: root.paletteColors.subtext0 || sharedTheme.subtext0
        property color overlay2: root.paletteColors.overlay2 || sharedTheme.overlay2
        property color overlay1: root.paletteColors.overlay1 || sharedTheme.overlay1
        property color overlay0: root.paletteColors.overlay0 || sharedTheme.overlay0
        property color surface2: root.paletteColors.surface2 || sharedTheme.surface2
        property color surface1: root.paletteColors.surface1 || sharedTheme.surface1
        property color surface0: root.paletteColors.surface0 || sharedTheme.surface0
        property color base: root.paletteColors.base || sharedTheme.base
        property color mantle: root.paletteColors.mantle || sharedTheme.mantle
        property color crust: root.paletteColors.crust || sharedTheme.crust
    }

    PersistentProperties {
        id: styleState
        reloadableId: "persistentStyling"

        property color bg0: colorsObj.crust
        property color bg1: colorsObj.mantle
        property color bg2: colorsObj.base
        property color bg3: colorsObj.surface0
        property color bg4: colorsObj.surface1
        property color bg5: colorsObj.surface2
        property color bg6: colorsObj.overlay0
        property color bg7: colorsObj.overlay1
        property color bg8: colorsObj.overlay2

        property color text0: colorsObj.text
        property color text1: colorsObj.subtext0
        property color text2: colorsObj.subtext1

        property color primaryAccent: colorsObj.blue
        property color secondaryAccent: colorsObj.sky

        property color good: colorsObj.green
        property color normal: colorsObj.text
        property color warning: colorsObj.yellow
        property color urgent: colorsObj.peach
        property color critical: colorsObj.red
        property color close: colorsObj.red

        property color bluetooth: colorsObj.blue
        property color activeIndicator: colorsObj.green

        property color cursor: colorsObj.rosewater
        property color cursorText: colorsObj.crust

        property color link: colorsObj.blue
        property color linkHover: colorsObj.sky
        property color linkVisited: colorsObj.lavender

        property color selectionBackground: colorWithOpacity(colorsObj.overlay2, 0.24)
        property color selectionBackgroundActive: colorWithOpacity(colorsObj.overlay2, 0.3)
        property color selectionText: colorsObj.text

        property color placeholderText: colorsObj.overlay1
        property color textOnAccent: colorsObj.base
        property color info: colorsObj.teal

        property string density: sharedTheme.density
        property int controlHeight: sharedTheme.controlHeight
        property bool rounded: false
        property int radius: sharedTheme.radius
        property int margin: radius

        property url wallpaper: Qt.resolvedUrl("../assets/frontal-phenix-wallpaper.svg")

        property double statusIconScaler: 0.55
    }

    PersistentProperties {
        id: barObj
        reloadableId: "persistentBar"
        readonly property string statusIndicatorStyle: Quickshell.env("PHENIX_STATUS_INDICATOR_STYLE") || "underline"
    }

    // Defer configuration until Config and all of its children exist.
    function syncProfilerSettings() {
        Profiler.applySettings({
            devMode: behaviourObj.devMode,
            installed: behaviourObj.profilerInstalled,
            mode: behaviourObj.profilerMode,
            maxEvents: behaviourObj.profilerMaxEvents,
            maxSamplesPerName: behaviourObj.profilerMaxSamplesPerName
        })
    }

    Component.onCompleted: Qt.callLater(root.syncProfilerSettings)

    PersistentProperties {
        id: behaviourObj
        reloadableId: "persistentBehaviour"

        property int peekCloseDelay: 250
        property double hoverBgOpacity: 0.2
        property bool devMode: false

        property bool profilerInstalled: false
        property string profilerMode: "off"
        property int profilerMaxEvents: 50000
        property int profilerMaxSamplesPerName: 512

        onDevModeChanged: Qt.callLater(root.syncProfilerSettings)
        onProfilerInstalledChanged: Qt.callLater(root.syncProfilerSettings)
        onProfilerModeChanged: Qt.callLater(root.syncProfilerSettings)
        onProfilerMaxEventsChanged: Qt.callLater(root.syncProfilerSettings)
        onProfilerMaxSamplesPerNameChanged: Qt.callLater(root.syncProfilerSettings)

        property int loggerMaxEvents: 20000
        property int loggerMaxPayloads: 10000

        property bool loggerInstalled: false
        property int loggerInstalledMaxLevel: -1
        property int loggerRuntimeMaxLevel: -1

        readonly property QtObject animation: QtObject {
            property double duration_multiplier: 1.0
            readonly property bool enabled: duration_multiplier !== 0
            function calc(baseDurationSeconds) {
                return baseDurationSeconds * 1000 * (duration_multiplier || 0);
            }

        }
    }

    readonly property Palette styling: Palette {
        accent: styleState.primaryAccent
        alternateBase: styleState.bg4
        base: styleState.bg0
        brightText: styleState.textOnAccent
        button: styleState.bg3
        buttonText: styleState.text0
        dark: styleState.bg2
        highlight: styleState.selectionBackgroundActive
        highlightedText: styleState.selectionText
        light: styleState.bg5
        link: styleState.link
        linkVisited: styleState.linkVisited
        mid: styleState.bg4
        midlight: styleState.bg5
        placeholderText: styleState.placeholderText
        shadow: colorWithOpacity(styleState.bg2, 0.85)
        text: styleState.text0
        toolTipBase: styleState.bg4
        toolTipText: styleState.text0
        window: styleState.bg0
        windowText: styleState.text0

        disabled: ColorGroup {
            text: styleState.bg7
            buttonText: styleState.bg7
            windowText: styleState.bg7
            highlight: colorWithOpacity(styleState.bg8, 0.15)
            highlightedText: styleState.selectionText
            link: styleState.link
            linkVisited: styleState.linkVisited
            base: styleState.bg0
            button: styleState.bg3
        }

        inactive: ColorGroup {
            text: styleState.text1
            buttonText: styleState.text1
            windowText: styleState.text1
            highlight: styleState.selectionBackground
            highlightedText: styleState.selectionText
            link: styleState.link
            linkVisited: styleState.linkVisited
            base: styleState.bg0
            button: styleState.bg3
        }

        property color bg0: styleState.bg0
        property color bg1: styleState.bg1
        property color bg2: styleState.bg2
        property color bg3: styleState.bg3
        property color bg4: styleState.bg4
        property color bg5: styleState.bg5
        property color bg6: styleState.bg6
        property color bg7: styleState.bg7
        property color bg8: styleState.bg8

        property color text0: styleState.text0
        property color text1: styleState.text1
        property color text2: styleState.text2

        property color primaryAccent: styleState.primaryAccent
        property color secondaryAccent: styleState.secondaryAccent

        property color good: styleState.good
        property color normal: styleState.normal
        property color warning: styleState.warning
        property color urgent: styleState.urgent
        property color critical: styleState.critical
        property color close: styleState.close

        property color bluetooth: styleState.bluetooth
        property color activeIndicator: styleState.activeIndicator

        property color cursor: styleState.cursor
        property color cursorText: styleState.cursorText

        property color linkHover: styleState.linkHover

        property color selectionBackground: styleState.selectionBackground
        property color selectionBackgroundActive: styleState.selectionBackgroundActive
        property color selectionText: styleState.selectionText

        property color textOnAccent: styleState.textOnAccent
        property color placeholderTextColor: styleState.placeholderText
        property color info: styleState.info

        property bool rounded: styleState.rounded
        property alias radius: styleState.radius
        readonly property int shapeRadius: root.controlMetrics.outerRadius
        function nestedRadius(outerRadius, horizontalInset, verticalInset = horizontalInset) {
            return Styles.nestedRadius(outerRadius, horizontalInset, verticalInset);
        }

        property alias density: styleState.density
        property alias controlHeight: styleState.controlHeight
        property int margin: styleState.margin

        property double statusIconScaler: styleState.statusIconScaler
    }

    readonly property Palette palette: styling

    readonly property QtObject motion: QtObject {
        readonly property SharedStyle.MotionPalette palette: SharedStyle.MotionPalette {
            durationScale: behaviour.animation.duration_multiplier
            marquee: ({
                startPauseMs: envNumber("PHENIX_MARQUEE_START_PAUSE_MS"),
                endPauseMs: envNumber("PHENIX_MARQUEE_END_PAUSE_MS"),
                pixelsPerSecond: envNumber("PHENIX_MARQUEE_PIXELS_PER_SECOND")
            })
            function envNumber(name) {
                const value = Quickshell.env(name);
                return value?.trim() ? Number(value) : undefined;
            }
        }
        readonly property int micro: palette.duration(SharedStyle.MotionPalette.Feedback)
        readonly property int short: palette.duration(SharedStyle.MotionPalette.Change)
        readonly property int medium: palette.duration(SharedStyle.MotionPalette.Disclosure)
        readonly property int long: palette.duration(SharedStyle.MotionPalette.Panel)
    }

    readonly property alias colors: colorsObj
    readonly property alias wallpaper: styleState.wallpaper
    readonly property alias bar: barObj
    readonly property alias behaviour: behaviourObj
}
