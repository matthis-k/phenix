import QtQuick
import QtQuick.Layouts
import qs.animations as Animations
import qs.services

ActionButton {
    id: root

    property string iconName: ""
    property string fallbackIconName: iconName
    property string title: ""
    property string subtitle: ""
    property string status: ""
    property color iconColor: Config.styling.text0
    property bool tintIconSource: false
    property color titleColor: Config.styling.text0
    property color subtitleColor: Config.styling.text2
    property color statusColor: Config.styling.text1
    property Component accessory: null
    property int iconSlotWidth: 28
    property int iconSize: 22
    property int titleSize: 16
    property int subtitleSize: 12
    property int statusSize: 12
    property int contentSpacing: -1
    property int textSpacing: -1
    property int minimumRowHeight: 36
    property int iconAlignment: Qt.AlignVCenter
    property int statusAlignment: Qt.AlignVCenter
    readonly property bool hasIcon: iconName !== "" || String(iconSource) !== ""
    readonly property bool hasStatus: status !== ""
    readonly property bool hasAccessory: accessory !== null

    accessibleName: title
    accessibleDescription: [subtitle, status].filter(Boolean).join("\n")

    Layout.fillWidth: true
    horizontalPadding: Config.spacing.rowInset
    verticalPadding: Config.spacing.rowInset
    implicitHeight: Math.max(minimumRowHeight, rowContent.implicitHeight + verticalPadding * 2)
    highlightSide: ActiveIndicator.Side.Left
    roundedHighlight: true
    // Fade the full-size fill without distorting its rounded corners.
    highlightAnimationMode: ActiveIndicator.AnimationMode.None
    highlightThickness: Config.spacing.xxs

    contentItem: Item {
        implicitWidth: rowContent.implicitWidth + root.horizontalPadding * 2
        implicitHeight: root.implicitHeight

        GridLayout {
            id: rowContent

            // Move the existing slots instead of creating a second set of
            // controls. A focused accessory keeps its identity.
            readonly property bool accessoryReady: accessoryLoader.item
                ? accessoryLoader.item.implicitWidth > 0 && accessoryLoader.item.implicitHeight > 0 : false
            readonly property real titleBudget: width
                - (root.hasIcon ? root.iconSlotWidth + columnSpacing : 0)
                - (root.hasStatus ? statusLabel.implicitWidth + columnSpacing : 0)
                - (accessoryReady ? accessoryLoader.item.implicitWidth + columnSpacing : 0)
            readonly property bool stacked: (root.hasStatus || accessoryReady)
                && titleBudget < Math.min(titleLabel.naturalWidth, Config.spacing.unit * 20)
            readonly property bool separateStatus: stacked && root.hasStatus && accessoryReady
                && statusLabel.implicitWidth + accessoryLoader.item.implicitWidth
                    + columnSpacing + Config.spacing.xxs > width

            columns: 4
            rowSpacing: Config.spacing.textPair
            columnSpacing: root.contentSpacing >= 0 ? root.contentSpacing : Config.spacing.gap("actions")
            anchors {
                fill: parent
                leftMargin: root.horizontalPadding
                rightMargin: root.horizontalPadding
                topMargin: root.verticalPadding
                bottomMargin: root.verticalPadding
            }

            Item {
                visible: root.hasIcon
                Layout.row: 0
                Layout.column: 0
                Layout.preferredWidth: root.hasIcon ? root.iconSlotWidth : 0
                Layout.minimumWidth: root.hasIcon ? root.iconSlotWidth : 0
                Layout.maximumWidth: root.hasIcon ? root.iconSlotWidth : 0
                Layout.preferredHeight: root.iconSize
                Layout.alignment: root.iconAlignment

                Loader {
                    anchors.fill: parent
                    active: root.hasIcon

                    sourceComponent: Icon {
                        iconName: root.iconName
                        source: String(root.iconSource) === "" ? undefined : root.iconSource
                        fallbackIconName: root.fallbackIconName
                        color: String(root.iconSource) === "" || root.tintIconSource ? root.iconColor : null
                        implicitSize: root.iconSize

                        Animations.StateColorBehavior on color {
                        }
                    }
                }
            }

            SemanticColumn {
                group: SemanticColumn.TextPair
                Layout.row: 0
                Layout.column: 1
                Layout.columnSpan: rowContent.stacked ? 3 : 1
                Layout.minimumWidth: 0
                Layout.fillWidth: true
                Layout.alignment: Qt.AlignVCenter
                gapOverride: root.textSpacing

                MarqueeLabel {
                    id: titleLabel
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    hoverTarget: root
                    motionEnabled: Config.behaviour.animation.enabled
                    text: root.title
                    textFormat: Text.PlainText
                    color: root.titleColor
                    font.bold: true
                    font.pixelSize: root.titleSize

                    Animations.StateColorBehavior on color {
                    }
                }

                Text {
                    Layout.fillWidth: true
                    visible: text !== ""
                    text: root.subtitle
                    textFormat: Text.PlainText
                    color: root.subtitleColor
                    font.pixelSize: root.subtitleSize
                    elide: Text.ElideRight

                    Animations.StateColorBehavior on color {
                    }
                }
            }

            Text {
                id: statusLabel
                objectName: "dashboardRowStatus"
                visible: root.hasStatus
                Layout.row: rowContent.stacked ? 1 : 0
                Layout.column: rowContent.stacked ? 0 : 2
                Layout.columnSpan: rowContent.separateStatus ? 4 : rowContent.stacked ? 3 : 1
                Layout.minimumWidth: 0
                Layout.fillWidth: rowContent.stacked
                Layout.leftMargin: rowContent.stacked && !root.mirrored ? Config.spacing.xxs : 0
                Layout.rightMargin: rowContent.stacked && root.mirrored ? Config.spacing.xxs : 0
                Layout.alignment: root.statusAlignment
                elide: Text.ElideRight
                horizontalAlignment: rowContent.stacked ? Text.AlignLeft : Text.AlignRight
                text: root.status
                textFormat: Text.PlainText
                color: root.statusColor
                font.pixelSize: root.statusSize
                font.bold: true

                Animations.StateColorBehavior on color {
                }
            }

            Loader {
                id: accessoryLoader
                active: root.hasAccessory
                visible: rowContent.accessoryReady
                sourceComponent: root.accessory
                Layout.row: rowContent.stacked ? (rowContent.separateStatus ? 2 : 1) : 0
                Layout.column: 3
                Layout.minimumWidth: implicitWidth
                Layout.preferredWidth: implicitWidth
                Layout.preferredHeight: implicitHeight
                Layout.alignment: Qt.AlignRight | Qt.AlignVCenter
            }
        }
    }
}
