import QtQuick
import QtQuick.Layouts
import Quickshell

import qs.services
import qs.components

Item {
    id: root

    required property string downloadText
    required property string uploadText
    property real signalStrength: 0
    property bool ratesAvailable: true
    property bool showSignal: false
    property string signalIcon: "network-wireless-symbolic"
    property color accentColor: Config.colors.blue
    property int metricMinimumWidth: 82
    property int metricPreferredWidth: 96
    readonly property int visibleMetricCount: (ratesAvailable ? 2 : 1) + (showSignal ? 1 : 0)

    Layout.fillWidth: true
    implicitHeight: metrics.implicitHeight

    SemanticRow {
        id: metrics

        anchors.horizontalCenter: parent.horizontalCenter
        width: root.ratesAvailable ? Math.min(
            root.width,
            root.visibleMetricCount * root.metricPreferredWidth
                + (root.visibleMetricCount - 1) * spacing) : root.width

        SemanticLabel {
            Layout.fillWidth: true
            visible: !root.ratesAvailable
            role: SemanticLabel.Supporting
            horizontalAlignment: Text.AlignHCenter
            text: qsTr("Traffic data unavailable")
            wrapMode: Text.Wrap
        }

        Metric {
            visible: root.ratesAvailable
            iconName: "go-up-symbolic"
            value: root.uploadText
            accessibleLabel: qsTr("Upload")
        }

        Metric {
            visible: root.ratesAvailable
            iconName: "go-down-symbolic"
            value: root.downloadText
            accessibleLabel: qsTr("Download")
        }

        Metric {
            visible: root.showSignal
            iconName: root.signalIcon
            value: `${Math.round(root.signalStrength * 100)}%`
            accessibleLabel: qsTr("Signal strength")
        }
    }

    component Metric: Item {
        id: metric

        required property string iconName
        required property string value
        required property string accessibleLabel

        Layout.fillWidth: true
        Layout.minimumWidth: root.metricMinimumWidth
        Layout.preferredWidth: root.metricPreferredWidth
        implicitHeight: metricContent.implicitHeight

        SemanticRow {
            id: metricContent
            anchors.centerIn: parent
            group: SemanticRow.Compact

            Icon {
                Layout.preferredWidth: 16
                Layout.preferredHeight: 16
                iconName: metric.iconName
                color: root.accentColor
                implicitSize: 16
            }

            Text {
                text: metric.value
                color: Config.styling.text0
                font.pixelSize: 12
                font.bold: true
                Accessible.name: metric.accessibleLabel
            }
        }
    }
}
