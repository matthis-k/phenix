import QtQuick
import QtQuick.Layouts

RowLayout {
    id: root

    property LayoutMetrics metrics: PhenixConfig.layout

    enum Group { Controls, Compact, LabelAndAction, Spacious, Flush }

    property int group: SemanticRow.Controls
    property real gapOverride: -1

    readonly property Item cornerContext: anchors.fill?.isPhenixSurface ? anchors.fill : null
    anchors.margins: cornerContext?.contentInset ?? 0

    spacing: {
        if (root.gapOverride >= 0)
            return root.gapOverride;
        switch (root.group) {
        case SemanticRow.Compact: return metrics.gap("pair");
        case SemanticRow.LabelAndAction: return metrics.gap("actions");
        case SemanticRow.Spacious: return metrics.gap("spacious");
        case SemanticRow.Flush: return metrics.gap("flush");
        default: return metrics.gap("controls");
        }
    }
}
