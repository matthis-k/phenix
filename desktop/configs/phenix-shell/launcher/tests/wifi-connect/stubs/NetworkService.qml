pragma Singleton
import QtQml
QtObject {
    readonly property var networks: []
    readonly property bool wifiAvailable: false
    readonly property bool wifiEnabled: false
    readonly property string wifiStatusIconName: "network-wireless-offline-symbolic"
    readonly property string accent: "#89b4fa"
    readonly property bool scanning: false
    readonly property bool busy: false
}
