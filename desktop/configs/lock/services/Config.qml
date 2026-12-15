pragma Singleton

import QtQuick
import "../style/Phenix/Style" as SharedStyle
import "../theme" as Shared

QtObject {
    id: config

    // Only the presentation tokens consumed by the packaged shared controls.
    // The locker has no dependency on interactive shell services or user config.
    readonly property Shared.PhenixTheme colors: Shared.PhenixTheme {}
    readonly property SharedStyle.Tones controlTones: colors.controlTones
    readonly property SharedStyle.LayoutMetrics spacing: SharedStyle.PhenixConfig.layout
    readonly property QtObject controlMetrics: QtObject {
        readonly property int hitHeight: config.colors.controlHeight
        readonly property real padding: 0
        readonly property real trackHeight: hitHeight - config.spacing.xs
        readonly property real sliderBodyHeight: spacing.sliderBodyHeight(hitHeight)
        readonly property int sliderNaturalLength: spacing.sliderNaturalLength
        readonly property int sliderMaximumLength: spacing.sliderMaximumLength
        readonly property real trackGap: config.spacing.xxs
        readonly property real markerWidth: config.spacing.xxs
        readonly property real outerRadius: config.colors.radius
        readonly property real innerRadius: outerRadius / 3
        readonly property real markerRadius: outerRadius / 4
        readonly property real thinTrackHeight: config.spacing.xxs
        readonly property real thinTrackRadius: Math.min(outerRadius, thinTrackHeight / 2)
    }
    readonly property QtObject styling: QtObject {
        readonly property color bg1: config.colors.mantle
        readonly property color bg2: config.colors.base
        readonly property color bg3: config.colors.surface0
        readonly property color bg4: config.colors.surface1
        readonly property color bg5: config.colors.surface2
        readonly property color text0: config.colors.text
        readonly property color text1: config.colors.subtext0
        readonly property color text2: config.colors.subtext1
        readonly property color primaryAccent: config.colors.blue
        readonly property color activeIndicator: config.colors.green
        readonly property int shapeRadius: config.colors.radius
    }
    readonly property QtObject behaviour: QtObject {
        readonly property real hoverBgOpacity: 0.2
        readonly property QtObject animation: QtObject {
            readonly property bool enabled: false
            function calc(seconds: real): int { return 0; }
        }
    }
    readonly property QtObject motion: QtObject {
        readonly property SharedStyle.MotionPalette palette: SharedStyle.MotionPalette { reducedMotion: true }
        readonly property int micro: palette.duration(SharedStyle.MotionPalette.Feedback)
        readonly property int short: palette.duration(SharedStyle.MotionPalette.Change)
        readonly property int medium: palette.duration(SharedStyle.MotionPalette.Disclosure)
        readonly property int long: palette.duration(SharedStyle.MotionPalette.Panel)
    }

    function colorWithOpacity(color: color, opacity: real): color {
        return Qt.rgba(color.r, color.g, color.b, opacity);
    }
}
