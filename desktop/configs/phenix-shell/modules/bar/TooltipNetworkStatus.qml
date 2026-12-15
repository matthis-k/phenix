import QtQuick
import QtQuick.Layouts
import qs.components
import qs.services
import "../quickmenu/network/VpnCountryCode.js" as CountryCode

ColumnLayout {
    id: root

    required property var network
    required property var vpn
    readonly property var signalStrength: network.wifi.connectedNetwork?.strength
    readonly property string wifiSignal: Number.isFinite(signalStrength) && signalStrength >= 0 && signalStrength <= 100
        ? qsTr("Wi-Fi · %1%").arg(Math.round(signalStrength)) : qsTr("Wi-Fi")
    readonly property string vpnCode: vpn.connected ? CountryCode.forName(vpn.country).toLowerCase() : ""
    readonly property var flagCodes: ["au", "at", "be", "ca", "ch", "de", "es", "fr", "gb", "it", "jp", "nl", "no", "pl", "se", "us"]
    readonly property url flagSource: flagCodes.includes(vpnCode) ? Qt.resolvedUrl("../../assets/flags/" + vpnCode + (vpnCode === "es" ? ".png" : ".svg")) : ""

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
                objectName: "vpnTooltipFlag"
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

    StatusLine {
        visible: root.vpn.available || root.vpn.connecting || root.vpn.connected
        glyph: root.vpn.glyph
        glyphColor: root.vpn.accent
        flag: root.flagSource
        label: (root.vpn.connected && root.vpn.location) || root.vpn.statusText
        note: qsTr("VPN")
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
