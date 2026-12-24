import QtQuick
import QtQuick.Layouts
import "../../../services/domains" as Model

import qs.services
import qs.components

DashboardSection {
    id: root
    required property Model.NetworkDomain networkState
    required property Model.TrafficState traffic
    property QtObject interactionState: null
    property var networks: []
    property int contentWidth: 320
    property int rowHeight: 36
    property int iconSlotWidth: 28
    property int itemIconSize: 22
    property int itemTextSize: 16
    property int itemSubtextSize: 12
    property int verticalPadding: Config.spacing.itemStack
    property var tabSwipeTarget: null

    function revealFirstNetwork() {
        const flickable = networkScroll.contentItem;
        if (flickable)
            flickable.contentY = flickable.originY;
    }

    Layout.fillWidth: true
    readonly property bool showNetworkList: root.networkState.wifi.wifiEnabled && networks.length > 0
    Layout.fillHeight: showNetworkList
    Layout.minimumHeight: showNetworkList ? 120 : implicitHeight
    Layout.preferredHeight: showNetworkList ? 120 : implicitHeight
    fillBodyHeight: showNetworkList
    title: qsTr("Wi-Fi")
    subtitle: {
        if (!root.networkState.wifi.wifiEnabled) return qsTr("Off");
        return root.networkState.wifi.scanning ? qsTr("Scanning…") : "";
    }
    headerAccessory: Component {
        SemanticRow {
            DashboardIconButton {
                objectName: "wifiDiscoveryButton"
                visible: root.networkState.wifi.wifiEnabled
                enabled: root.networkState.wifi.wifiAvailable && !root.networkState.wifi.busy
                iconName: "view-refresh-symbolic"
                fallbackIconName: "view-refresh-symbolic"
                accessibleName: root.networkState.wifi.scanning ? qsTr("Scanning for Wi-Fi networks") : qsTr("Scan for Wi-Fi networks")
                onClicked: root.networkState.wifi.rescan()
            }
            DomainToggleSwitch {
                objectName: "wifiRadioToggle"
                readonly property var domain: root.networkState.wifi
                enabled: domain.switchAvailable
                observedChecked: domain.checked
                accentColor: domain.accent
                Accessible.name: domain.switchLabel
                onChangeRequested: requested => domain.toggleRequested(requested)
            }
        }
    }

    SnapshotListModel {
        id: scanModel
        items: root.showNetworkList && root.networkState.wifi.wifiAvailable
            ? root.networkState.wifi.scanRows(root.networks) : []
    }

    DashboardScrollArea {
        id: networkScroll
        visible: root.showNetworkList
        Layout.fillWidth: true
        Layout.fillHeight: true
        compactContent: true
        tabSwipeTarget: root.tabSwipeTarget

        Repeater {
            model: scanModel.model

            delegate: NetworkRow {
                networkState: root.networkState
                traffic: root.traffic
                forcedDetailed: root.inheritedDetailed
                onConnectRequested: (network, password) => root.networkState.wifi.connectSelectedNetwork(network, password)
                onDisconnectRequested: root.networkState.wifi.disconnectWifi()
                required property var payload
                Layout.fillWidth: true
                network: payload.network
                interactionState: root.interactionState
                contentWidth: root.contentWidth
                rowHeight: root.rowHeight
                iconSlotWidth: root.iconSlotWidth
                itemIconSize: root.itemIconSize
                itemTextSize: root.itemTextSize
                itemSubtextSize: root.itemSubtextSize
                verticalPadding: root.verticalPadding
            }
        }

    }

    Text {
        visible: root.networkState.wifi.wifiEnabled && !root.networkState.wifi.scanning && root.networks.length === 0
        text: qsTr("No networks found")
        color: Config.styling.text2
        font.pixelSize: 12
    }
}
