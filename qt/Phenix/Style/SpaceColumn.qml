import QtQuick
import QtQuick.Layouts

ColumnLayout {
    // Opt-in prototype. Only nested SpaceColumns count, not wrapper Items.
    readonly property int phenixSpacingDepth: {
        for (let node = parent; node; node = node.parent) {
            if (node.phenixSpacingDepth !== undefined)
                return node.phenixSpacingDepth + 1;
        }
        return 0;
    }
    spacing: PhenixConfig.spacingUnit * Math.max(1, 4 / Math.pow(2, phenixSpacingDepth))
}
