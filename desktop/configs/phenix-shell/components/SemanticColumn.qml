import QtQuick.Layouts
import qs.services

// The relationship between siblings matters, not how far they are from the QML root.
// Qt Quick Layouts omits invisible children and their gaps automatically.
ColumnLayout {
    id: root

    enum Group { Content, Compact, TextPair, Sections, Launcher }

    property int group: SemanticColumn.Content
    property real gapOverride: -1

    spacing: {
        if (root.gapOverride >= 0)
            return root.gapOverride;
        switch (root.group) {
        case SemanticColumn.Compact: return Config.spacing.itemStack;
        case SemanticColumn.TextPair: return Config.spacing.textPair;
        case SemanticColumn.Sections: return Config.spacing.sectionGap;
        case SemanticColumn.Launcher: return Config.spacing.rowContentGap;
        default: return Config.spacing.sectionContent;
        }
    }
}
