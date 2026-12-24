pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import qs.services
import qs.components

ActionButton {
    id: link

    required property string label
    property bool navigationAvailable: true
    signal openRequested
    property bool marquee: false
    property string status: ""
    property string glyph: ""
    property string fallbackGlyph: "dialog-warning-symbolic"
    property bool showChevron: true
    property bool compactLayout: false
    property color glyphColor: Config.styling.text1

    Layout.fillWidth: true
    Layout.fillHeight: true
    Layout.minimumWidth: 0
    implicitHeight: Config.controlMetrics.hitHeight + (link.compactLayout ? Config.spacing.xxs : Config.spacing.sm)
    enabled: link.navigationAvailable
    backgroundColor: "transparent"
    pressedBackgroundColor: Config.styling.bg4
    highlightThickness: 0
    accessibleName: qsTr("Open %1 details").arg(link.label)
    accessibleDescription: link.status
    onClicked: link.openRequested()

    contentItem: SemanticRow {
        group: link.showChevron ? SemanticRow.Controls : SemanticRow.Compact
        Icon {
            visible: link.glyph !== ""
            iconName: link.glyph
            fallbackIconName: link.fallbackGlyph
            color: link.glyphColor
            implicitSize: 16
            Layout.preferredWidth: 16
            Layout.preferredHeight: 16
            Layout.alignment: Qt.AlignVCenter
        }

        SemanticColumn {
            group: SemanticColumn.Flush
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            SemanticLabel {
                role: SemanticLabel.Heading
                Layout.fillWidth: true
                text: link.label
                elide: Text.ElideRight
            }
            MarqueeLabel {
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                visible: text !== ""
                hoverTarget: link
                motionEnabled: Config.behaviour.animation.enabled
                    && link.marquee
                text: link.status
                color: Config.styling.text2
                font.pixelSize: 11
            }
        }

        Icon {
            visible: link.showChevron
            iconName: "go-next-symbolic"
            fallbackIconName: "go-next-symbolic"
            color: link.hovered || link.visualFocus ? link.glyphColor : Config.styling.text1
            implicitSize: 12
            Layout.preferredWidth: 12
            Layout.preferredHeight: 12
        }
    }
}
