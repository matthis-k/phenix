import QtQuick
import QtQuick.Layouts
import qs.services

Item {
    id: root

    required property string label
    property string iconName: ""
    property string fallbackIconName: "dialog-warning-symbolic"
    property color accentColor: Config.styling.primaryAccent
    property real from: 0
    property real to: 100
    property real value: 0
    property real stepSize: 1
    property bool readingAvailable: true
    property bool commitOnRelease: false
    signal valueCommitted(real value)

    implicitWidth: body.implicitWidth
    implicitHeight: body.implicitHeight

    SemanticColumn {
        id: body
        width: Math.min(parent.width, Config.controlMetrics.sliderMaximumLength)
        group: SemanticColumn.TextPair

        SemanticRow {
            Layout.fillWidth: true

            Icon {
                visible: root.iconName !== ""
                iconName: root.iconName
                fallbackIconName: root.fallbackIconName
                color: root.accentColor
                implicitSize: 16
            }

            SemanticLabel {
                text: root.label
                role: SemanticLabel.Supporting
                Layout.fillWidth: true
            }

            LevelValueEntry {
                objectName: root.objectName + ":value"
                slider: rail
                readingAvailable: root.readingAvailable
                unavailableText: qsTr("Unavailable")
            }
        }

        LevelSlider {
            id: rail
            objectName: root.objectName + ":rail"
            Layout.fillWidth: true
            enabled: root.readingAvailable
            Accessible.name: root.label
            from: root.from
            to: root.to
            stepSize: root.stepSize
            setPoint: root.value
            commitOnRelease: root.commitOnRelease
            accentColor: root.accentColor
            onCommitted: value => root.valueCommitted(value)
        }
    }
}
