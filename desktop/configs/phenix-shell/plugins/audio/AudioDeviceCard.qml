import QtQuick
import QtQuick.Layouts
import qs.animations as Animations
import qs.components
import qs.services

Rectangle {
    id: root

    property string title: ""
    property string iconName: "audio-volume-high-symbolic"
    property color iconColor: accentColor
    property string valueText: ""
    property real from: 0
    property real to: 100
    property real value: 0
    property real stepSize: 1
    property bool sliderEnabled: true
    property color accentColor: Config.styling.text1
    property bool showDefaultBadge: false
    property string defaultBadgeText: qsTr("Default")
    property bool iconEnabled: true
    property bool muted: false
    property bool defaultActionAvailable: false

    signal makeDefaultRequested
    signal iconClicked
    signal valueModified(real value)

    Layout.fillWidth: true
    color: Config.styling.bg3
    radius: Config.styling.shapeRadius
    implicitHeight: content.implicitHeight + Config.spacing.xs * 2

    Animations.StateColorBehavior on color {
    }

    ColumnLayout {
        id: content
        anchors.fill: parent
        anchors.margins: Config.spacing.xs
        spacing: Config.spacing.xs

        SemanticRow {
            Layout.fillWidth: true

            Text {
                Layout.fillWidth: true
                text: root.title
                color: Config.styling.text0
                font.pixelSize: 14
                font.bold: true
                elide: Text.ElideRight
            }

            Text {
                visible: root.showDefaultBadge || root.muted
                text: root.muted
                    ? (root.showDefaultBadge ? qsTr("Default · Muted") : qsTr("Muted"))
                    : root.defaultBadgeText
                color: root.accentColor
                font.pixelSize: 12
                font.bold: true
            }

            SmallButton {
                visible: root.defaultActionAvailable
                text: qsTr("Use")
                accessibleName: qsTr("Use %1 as the default device").arg(root.title)
                toolTipText: accessibleName
                onClicked: root.makeDefaultRequested()
            }

            DashboardIconButton {
                objectName: "audioDeviceMute"
                enabled: root.iconEnabled
                Layout.preferredWidth: Math.max(40, implicitWidth)
                Layout.preferredHeight: Math.max(40, implicitHeight)
                iconName: root.iconName
                iconColor: root.iconColor
                accentColor: root.accentColor
                accessibleName: root.muted ? qsTr("Unmute %1").arg(root.title) : qsTr("Mute %1").arg(root.title)
                onClicked: root.iconClicked()
            }
        }

        AudioLevelSlider {
            Layout.fillWidth: true
            showIcon: false
            valueText: root.valueText
            from: root.from
            to: root.to
            value: root.value
            stepSize: root.stepSize
            enabled: root.sliderEnabled
            muted: root.muted
            accentColor: root.accentColor
            onValueModified: (value) => root.valueModified(value)
        }
    }
}
