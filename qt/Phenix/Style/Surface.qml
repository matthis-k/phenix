import QtQuick
import "Geometry.js" as Geometry
import "Paint.js" as Paint

Rectangle {
    id: root

    // A direct anchored child can set its inset. A control background only
    // consumes the radius: its owner is already positioned by the layout.
    property real inset: -1
    property real contentInset: 0
    property bool uniform: false
    readonly property bool isPhenixSurface: true
    readonly property Item owner: parent?.background === root ? parent : root
    readonly property Item group: owner.parent?.isPhenixControlGroup ? owner.parent : null
    readonly property var parentSurface: owner === root && anchors.fill ? Geometry.enclosing(root) : null
    property Item cornerOf: group?.cornerOf ?? (parentSurface && parentSurface.inset >= 0 ? parentSurface.surface : null)
    property var exteriorSeams: null
    property bool joinsLeft: group?.hasNeighbor(owner, -1) ?? false
    property bool joinsRight: group?.hasNeighbor(owner, 1) ?? false
    property bool joinsAbove: group?.hasVerticalNeighbor(owner, -1) ?? false
    property bool joinsBelow: group?.hasVerticalNeighbor(owner, 1) ?? false

    // Explicit color replaces this binding; a base override keeps state tinting.
    readonly property Item colorParentSurface: Paint.enclosingSurface(owner)
    property Tones tones: colorParentSurface?.tones ?? cornerOf?.tones ?? Metrics.tones
    // "layer" starts a stepped palette scope. Plain child surfaces within it
    // inherit that policy; a native control keeps its semantic "control" role.
    property string fillRole: "auto"
    property var surfaceColor
    property string accentName: ""
    property color stateAccent: tones.resolveAccent(accentName, tones.accent)
    readonly property bool layered: fillRole === "layer" || (colorParentSurface?.layered ?? false)
    readonly property string effectiveRole: fillRole !== "auto" ? fillRole
        : owner !== root ? "control" : layered ? "layer" : "card"
    readonly property int roleStep: {
        switch (effectiveRole) {
        case "layer": return (colorParentSurface?.surfaceDepth ?? -1) + 1;
        case "window": return 0;
        case "control": return 2;
        case "accent": return colorParentSurface?.surfaceDepth ?? 0;
        default: return 1;
        }
    }
    readonly property int surfaceDepth: color.a === 0 ? (colorParentSurface?.surfaceDepth ?? -1) : roleStep
    readonly property color roleColor: {
        if (surfaceColor !== undefined && surfaceColor !== null) return surfaceColor;
        switch (effectiveRole) {
        case "layer": return tones.surfaceTone(roleStep);
        case "window": return tones.window;
        case "control": return tones.control;
        case "accent": return stateAccent;
        default: return tones.card;
        }
    }
    readonly property color paintedBackground: Paint.over(color, colorParentSurface?.contentBackdrop ?? tones.window)
    // A composite that paints an internal tint can expose the true backdrop
    // once, rather than forwarding it from every button declaration.
    property color contentBackdrop: paintedBackground
    readonly property color foreground: Paint.foreground(tones.text, paintedBackground)

    color: owner === root ? roleColor
        : Paint.stateColor(roleColor, tones, owner.checkable && owner.checked, owner.hovered,
            owner.down, owner.enabled, surfaceColor !== undefined && surfaceColor !== null, stateAccent)

    radius: Metrics.baseRadius
    anchors.margins: Math.max(0, inset)
    readonly property real capRadius: Math.max(0, Math.min(width, height) / 2)
    readonly property real uniformMargin: {
        const offsets = [anchors.leftMargin, anchors.topMargin, anchors.rightMargin, anchors.bottomMargin];
        return offsets.every(offset => offset >= 0 && offset === offsets[0]) ? offsets[0] : -1;
    }
    readonly property real setback: !cornerOf ? 0 : anchors.fill === cornerOf ? uniformMargin
        : group?.cornerOf === cornerOf ? group.cornerInset
        : parentSurface?.surface === cornerOf && parentSurface.inset >= 0 ? parentSurface.inset
        : inset >= 0 ? inset : cornerOf.contentInset

    readonly property var resolved: Geometry.corners(
        cornerOf && setback >= 0 ? cornerOf.paintRadii : [radius, radius, radius, radius],
        Math.max(0, setback), capRadius,
        exteriorSeams ?? [joinsAbove || joinsLeft, joinsAbove || joinsRight, joinsBelow || joinsRight, joinsBelow || joinsLeft],
        uniform)
    readonly property var paintRadii: [topLeftRadius, topRightRadius, bottomRightRadius, bottomLeftRadius]
        .map(r => Math.max(0, Math.min(capRadius, r)))

    topLeftRadius: resolved[0]
    topRightRadius: resolved[1]
    bottomRightRadius: resolved[2]
    bottomLeftRadius: resolved[3]
}
