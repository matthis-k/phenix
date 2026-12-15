import QtQuick
import QtQuick.Layouts

// The relationship between siblings matters, not how far they are from the QML root.
// Qt Quick Layouts omits invisible children and their gaps automatically.
ColumnLayout {
    id: root

    property LayoutMetrics metrics: PhenixConfig.layout

    enum Group { Content, Compact, TextPair, Sections, Launcher, Flush }

    property int group: SemanticColumn.Content
    property real gapOverride: -1

    // Only a fill relationship declares a card body; the QML object tree
    // alone does not say which surfaces are geometrically nested.
    readonly property Item cornerContext: anchors.fill?.isPhenixSurface ? anchors.fill : null
    anchors.margins: cornerContext?.contentInset ?? 0

    spacing: {
        if (root.gapOverride >= 0)
            return root.gapOverride;
        switch (root.group) {
        case SemanticColumn.Compact: return metrics.gap("items");
        case SemanticColumn.TextPair: return metrics.gap("pair");
        case SemanticColumn.Sections: return metrics.gap("sections");
        case SemanticColumn.Launcher: return metrics.gap("actions");
        case SemanticColumn.Flush: return metrics.gap("flush");
        default: return metrics.gap("content");
        }
    }
}
