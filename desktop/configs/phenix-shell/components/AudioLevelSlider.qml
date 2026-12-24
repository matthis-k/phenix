import QtQuick
import QtQuick.Layouts
import qs.services

Item {
    id: root

    property string iconName: "audio-volume-high-symbolic"
    property color iconColor: accentColor
    property bool showIcon: true
    property bool muted: false
    property string valueText: ""
    property string iconAccessibleName: ""
    property real from: 0
    property real to: 100
    property real value: 0
    property real stepSize: 1
    property bool enabled: true
    property color accentColor: Config.colors.blue
    property real iconSize: 20
    property real valueTextWidth: 42
    property int sliderFocusPolicy: Qt.TabFocus | Qt.ClickFocus
    property string sliderObjectName: ""

    signal iconClicked
    signal valueModified(real value)

    implicitWidth: row.implicitWidth
    implicitHeight: row.implicitHeight

    SemanticRow {
        id: row
        anchors.left: parent.left
        anchors.verticalCenter: parent.verticalCenter
        height: parent.height
        width: Math.min(parent.width, Config.controlMetrics.sliderMaximumLength
            + root.valueTextWidth + spacing + (root.showIcon ? root.iconSize + spacing : 0))

        DashboardIconButton {
            objectName: "audioLevelMute"
            visible: root.showIcon
            Layout.preferredWidth: root.iconSize
            Layout.minimumWidth: root.iconSize
            Layout.maximumWidth: root.iconSize
            Layout.preferredHeight: Config.controlMetrics.hitHeight
            iconName: root.iconName
            iconColor: root.iconColor
            accentColor: root.accentColor
            backgroundColor: "transparent"
            highlightThickness: 0
            accessibleName: root.iconAccessibleName
            onClicked: root.iconClicked()
        }

        LevelSlider {
            id: slider
            objectName: root.sliderObjectName
            Layout.fillWidth: true
            focusPolicy: root.sliderFocusPolicy
            enabled: root.enabled
            from: root.from
            to: root.to
            stepSize: root.stepSize
            setPoint: root.value
            accentColor: root.accentColor
            subdued: root.muted
            onCommitted: value => root.valueModified(value)
        }

        LevelValueEntry {
            minimumValueWidth: root.valueTextWidth
            readingAvailable: root.valueText !== "" && root.valueText !== "–"
            slider: slider
            muted: root.muted
            accentColor: root.accentColor
            fontSize: 11
        }

    }
}
