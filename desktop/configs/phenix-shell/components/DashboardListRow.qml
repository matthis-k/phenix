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

        SemanticRow {
            group: SemanticRow.LabelAndAction
            id: rowContent
            anchors {
                fill: parent
                leftMargin: root.horizontalPadding
                rightMargin: root.horizontalPadding
                topMargin: root.verticalPadding
                bottomMargin: root.verticalPadding
            }
            gapOverride: root.contentSpacing

            Item {
                visible: root.hasIcon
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
                Layout.fillWidth: true
                Layout.alignment: Qt.AlignVCenter
                gapOverride: root.textSpacing

                MarqueeLabel {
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
                visible: root.hasStatus
                Layout.alignment: root.statusAlignment
                horizontalAlignment: Text.AlignRight
                text: root.status
                textFormat: Text.PlainText
                color: root.statusColor
                font.pixelSize: root.statusSize
                font.bold: true

                Animations.StateColorBehavior on color {
                }
            }

            Loader {
                active: root.hasAccessory
                visible: active
                sourceComponent: root.accessory
                Layout.preferredWidth: item ? item.implicitWidth : 0
                Layout.preferredHeight: item ? item.implicitHeight : 0
                Layout.alignment: Qt.AlignVCenter
            }
        }
    }
}
