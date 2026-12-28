import QtQuick
import qs.animations as Animations
import qs.components
import qs.services

// The actions of the selected row as icons. The chosen one also shows its name.
Row {
    id: root

    required property var actions
    required property int chosen
    signal triggered(int index)

    objectName: "launcherActionStrip"
    visible: actions.length > 0
    spacing: Config.spacing.xxs

    Repeater {
        model: root.actions

        Rectangle {
            id: cell
            required property var modelData
            required property int index
            readonly property bool active: index === root.chosen
            readonly property color ink: active ? Config.styling.bg0 : Config.styling.text1

            implicitWidth: active ? content.implicitWidth + Config.spacing.sm * 2 : height
            implicitHeight: 26
            radius: height / 2
            color: active ? (modelData.destructive ? Config.colors.red : Config.styling.primaryAccent)
                : hover.hovered ? Config.styling.bg5 : "transparent"
            Accessible.role: Accessible.Button
            Accessible.name: modelData.label

            Animations.StateColorBehavior on color {
            }

            Row {
                id: content
                anchors.centerIn: parent
                spacing: Config.spacing.xs

                Icon {
                    anchors.verticalCenter: parent.verticalCenter
                    width: 15
                    height: 15
                    iconName: cell.modelData.icon
                    useBuiltInGlyph: false
                    color: cell.ink
                }

                Text {
                    anchors.verticalCenter: parent.verticalCenter
                    visible: cell.active
                    text: cell.modelData.label
                    color: cell.ink
                    font.pixelSize: 12
                }
            }

            HoverHandler {
                id: hover
            }

            TapHandler {
                gesturePolicy: TapHandler.ReleaseWithinBounds
                onTapped: root.triggered(cell.index)
            }
        }
    }
}
