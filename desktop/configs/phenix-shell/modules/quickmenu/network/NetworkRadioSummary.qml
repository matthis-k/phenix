import QtQuick
import QtQuick.Layouts
import qs.components
import "../../../services/domains" as Model

import qs.services

SemanticRow {
    id: root

    required property Model.WifiDomain wifi
    required property var network
    readonly property real frequency: Number(String(network?.frequency ?? "").match(/^\s*(\d+)(?:\s+MHz)?\s*$/i)?.[1] ?? 0)
    readonly property bool hasFrequency: Number.isFinite(frequency) && frequency > 0
    readonly property var channel: hasFrequency ? root.wifi.wifiChannel(frequency) : "unknown"
    readonly property string band: hasFrequency ? root.wifi.wifiBand(frequency) : "unknown"

    Layout.fillWidth: true

    SemanticLabel {
        Layout.fillWidth: true
        visible: !root.hasFrequency
        role: SemanticLabel.Supporting
        text: qsTr("Wi-Fi radio details unavailable")
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.Wrap
    }

    RadioMetric {
        visible: root.hasFrequency
        label: qsTr("Frequency")
        value: qsTr("%1 MHz").arg(root.frequency)
    }

    RadioMetric {
        visible: Number.isInteger(root.channel) && root.channel > 0
        label: qsTr("Channel")
        value: String(root.channel)
    }

    RadioMetric {
        visible: root.band !== "unknown"
        label: qsTr("Band")
        value: root.band
    }

    component RadioMetric: SemanticColumn {
        id: radioMetric

        required property string label
        required property string value

        Layout.fillWidth: true
        Layout.minimumWidth: 64
        group: SemanticColumn.Flush

        Text {
            Layout.fillWidth: true
            text: radioMetric.label
            color: Config.styling.text2
            font.pixelSize: 10
            elide: Text.ElideRight
            horizontalAlignment: Text.AlignHCenter
        }

        Text {
            Layout.fillWidth: true
            text: radioMetric.value
            color: Config.styling.text0
            font.pixelSize: 12
            font.bold: true
            elide: Text.ElideRight
            horizontalAlignment: Text.AlignHCenter
        }
    }
}
