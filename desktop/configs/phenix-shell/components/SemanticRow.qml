import QtQuick.Layouts
import qs.services

RowLayout {
    id: root

    enum Group { Controls, Compact, LabelAndAction }

    property int group: SemanticRow.Controls
    property real gapOverride: -1

    spacing: {
        if (root.gapOverride >= 0)
            return root.gapOverride;
        switch (root.group) {
        case SemanticRow.Compact: return Config.spacing.textPair;
        case SemanticRow.LabelAndAction: return Config.spacing.rowContentGap;
        default: return Config.spacing.inlineGap;
        }
    }
}
