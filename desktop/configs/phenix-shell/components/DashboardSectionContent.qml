import QtQuick.Layouts
import qs.services

SemanticColumn {
    id: root

    property int contentSpacing: -1

    gapOverride: root.contentSpacing
}
