import QtQuick
import QtQuick.Layouts
import qs.components
import qs.services

ColumnLayout {
    id: root

    required property var network
    readonly property var signalStrength: network.wifi.connectedNetwork?.strength
    readonly property string wifiSignal: Number.isFinite(signalStrength) && signalStrength >= 0 && signalStrength <= 100
        ? qsTr("Wi-Fi · %1%").arg(Math.round(signalStrength)) : qsTr("Wi-Fi")

    objectName: "networkTooltipContent"
    spacing: Config.spacing.xxs

    component StatusLine: RowLayout {
        id: line

        required property string glyph
        required property string label
        property string note: ""
        property color glyphColor: Config.styling.text1
        property url flag

        Layout.fillWidth: true
        spacing: Config.spacing.xs

        Item {
            Layout.preferredWidth: 17
            Layout.preferredHeight: 16

            Image {
                id: flagImage
                objectName: "networkTooltipEmblem"
                anchors.centerIn: parent
                width: 16
                height: 12
                source: line.flag
                visible: status === Image.Ready
                fillMode: Image.PreserveAspectFit
            }

            Icon {
                anchors.centerIn: parent
                iconName: line.glyph
                color: line.glyphColor
                implicitSize: 15
                visible: flagImage.status !== Image.Ready
            }
        }

        Text {
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            text: line.label
            textFormat: Text.PlainText
            color: Config.styling.text0
            font.pixelSize: 12
            elide: Text.ElideRight
        }

        Text {
            visible: text !== ""
            text: line.note
            textFormat: Text.PlainText
            color: Config.styling.text2
            font.pixelSize: 11
        }
    }

    StatusLine {
        visible: root.network.wired.connected
        glyph: "network-wired-symbolic"
        label: qsTr("Ethernet")
        note: qsTr("Connected")
    }

    StatusLine {
        visible: !!root.network.wifi.connectedSsid
        glyph: "network-wireless-symbolic"
        label: root.network.wifi.connectedSsid
        note: root.wifiSignal
    }

    Repeater {
        model: root.network.links
        StatusLine {
            required property var modelData
            visible: modelData.shown
            glyph: modelData.glyph
            glyphColor: modelData.accent
            flag: modelData.emblem
            label: modelData.summary
            note: modelData.label
        }
    }

    Text {
        visible: text !== ""
        Layout.fillWidth: true
        Layout.minimumWidth: 0
        text: root.network.connectivity === "portal" ? qsTr("Network sign-in required")
            : root.network.connectivity === "limited" ? qsTr("Limited connectivity")
            : root.network.connectivity === "none" ? qsTr("No internet") : ""
        textFormat: Text.PlainText
        color: Config.styling.warning
        font.pixelSize: 11
        elide: Text.ElideRight
    }
}
