import QtQuick
import "Paint.js" as Paint

// A projection for forms, not a second palette. Consumers can override
// a token or supply a host-owned form theme for compatibility.
QtObject {
    property Item target
    readonly property Item parentSurface: Paint.enclosingSurface(target)
    property Tones tones: parentSurface?.tones ?? PhenixConfig.tones
    property int unit: PhenixConfig.spacingUnit
    property real radius: PhenixConfig.baseRadius
    property int controlHeight: PhenixConfig.controlHeight
    property LayoutMetrics layout: PhenixConfig.layout

    readonly property Tones fallback: Tones {}
    readonly property Tones effectiveTones: tones ?? fallback

    readonly property int authControlHeight: Math.max(unit * 11, controlHeight + (layout?.md ?? unit * 4))
    readonly property color text: effectiveTones?.text ?? "transparent"
    readonly property color subtext1: effectiveTones?.mutedText ?? "transparent"
    readonly property color blue: effectiveTones?.accent ?? "transparent"
    readonly property color crust: effectiveTones?.onAccent ?? "transparent"
    readonly property color base: effectiveTones?.card ?? "transparent"
    readonly property color mantle: effectiveTones?.window ?? "transparent"
    readonly property color surface0: effectiveTones?.control ?? "transparent"
    readonly property color surface1: effectiveTones?.border ?? "transparent"
}
