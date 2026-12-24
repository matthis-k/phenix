import QtQuick
import Phenix.Style as Style
import Phenix.Hints
import "JoinedGeometry.js" as Joined
import "Style/Paint.js" as Paint
import "Style/Geometry.js" as Geometry

QtObject {
    id: root
    required property Item target
    property bool acceptsGrouping: false
    readonly property Item parentItem: target.parent
    readonly property int grouping: acceptsGrouping && parentItem ? parentItem.PhenixHints.grouping : PhenixHints.None
    readonly property real radiusHint: target.PhenixHints.radius
    readonly property string accentHint: target.PhenixHints.accent
    readonly property bool inGroup: grouping === PhenixHints.Auto || grouping === PhenixHints.Joined
    readonly property var corners: {
        if (!inGroup)
            return [false, false, false, false];
        const maxGap = grouping === PhenixHints.Joined ? 0.01 : config.joinThreshold - 0.01;
        return Joined.seams(target, parentItem, maxGap);
    }
    readonly property var enclosing: Geometry.enclosing(inGroup ? parentItem : target)
    readonly property var config: Style.PhenixConfig
    readonly property bool concentric: enclosing !== null && enclosing.inset >= 0
    readonly property Style.Tones tones: enclosing?.surface.tones ?? config.tones
    readonly property color accent: tones.resolveAccent(accentHint, tones.accent)
    readonly property real radius: Number.isFinite(radiusHint) && radiusHint >= 0 ? radiusHint
        : concentric ? Math.max(0, enclosing.surface.radius - enclosing.inset) : config.baseRadius
    readonly property real unit: Math.max(1, config.spacingUnit)

    function trackInk(enabled, hovered, down) {
        return Paint.stateColor(accent, tones, false, hovered, down, enabled, true);
    }
}
