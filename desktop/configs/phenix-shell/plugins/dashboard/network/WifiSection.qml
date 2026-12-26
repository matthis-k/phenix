import QtQuick
import QtQuick.Layouts
import Quickshell
import "../../../services/domains" as Model

import qs.services
import qs.components

SemanticColumn {
    id: root
    required property Model.NetworkDomain networkState
    required property Model.TrafficState traffic
    required property bool forcedDetailed
    property QtObject interactionState: null
    property var connectedNetworks: []
    property int contentWidth: 320
    property int rowHeight: 36
    property int iconSlotWidth: 28
    property int itemIconSize: 22
    property int itemTextSize: 16
    property int itemSubtextSize: 12
    property int verticalPadding: Config.spacing.itemStack
    readonly property var activeInterface: root.networkState.interfaces.active

    group: SemanticColumn.Flush

    DashboardSection {
        id: connectedSection
        inheritedDetailed: root.forcedDetailed
        Layout.fillWidth: true
        title: qsTr("Current connection")
        showDetailToggle: root.networkState.wired.connected

        DashboardRowCard {
            Layout.fillWidth: true
            visible: root.networkState.wired.connected
            heading: wiredHeading

            DashboardListRow {
                Layout.fillWidth: true
                id: wiredHeading
                active: true
                accentColor: Config.colors.blue
                fillOpacity: 0.12
                iconName: "network-wired-symbolic"
                iconColor: Config.colors.blue
                title: root.networkState.wired.deviceName || qsTr("Wired connection")
                subtitle: root.networkState.connectivityLabel(root.networkState.connectivity)
                status: qsTr("Connected")
                statusColor: Config.colors.blue
                iconSlotWidth: root.iconSlotWidth
                iconSize: root.itemIconSize
                titleSize: root.itemTextSize
                subtitleSize: root.itemSubtextSize
                verticalPadding: root.verticalPadding
                contentSpacing: Config.spacing.inlineGap
                accessory: Component {
                    SmallButton {
                        treatment: ActionButton.Outlined
                        text: qsTr("Disconnect")
                        accessibleName: qsTr("Disconnect wired connection")
                        onClicked: root.networkState.wired.disconnect()
                    }
                }
            }

            DashboardRowBody {
                visible: connectedSection.detailed && !!root.activeInterface
                followsHeader: true
                followedByAnotherBlock: true

                InfoRow {
                    Layout.fillWidth: true
                    visible: !!root.activeInterface && root.activeInterface.mac !== ""
                    iconName: "network-server-symbolic"
                    label: qsTr("Interface MAC")
                    value: root.activeInterface ? root.activeInterface.mac : ""
                }

                InfoRow {
                    Layout.fillWidth: true
                    visible: !!root.activeInterface
                    iconName: "network-server-symbolic"
                    label: qsTr("IPv4")
                    value: root.activeInterface
                        ? root.networkState.interfaces.formatAddresses(root.activeInterface.ipv4)
                        : ""
                }

                InfoRow {
                    Layout.fillWidth: true
                    visible: !!root.activeInterface && root.activeInterface.ipv6.length > 0
                    iconName: "network-server-symbolic"
                    label: qsTr("IPv6")
                    value: root.activeInterface
                        ? root.networkState.interfaces.formatAddresses(root.activeInterface.ipv6)
                        : ""
                }

                InfoRow {
                    Layout.fillWidth: true
                    visible: !!root.activeInterface
                    iconName: "dialog-information-symbolic"
                    label: qsTr("Link state / MTU")
                    value: root.activeInterface
                        ? `${root.activeInterface.state} · ${root.activeInterface.mtu}`
                        : ""
                }
            }
            NetworkMetricsRow {
                Layout.fillWidth: true
                Layout.leftMargin: Config.spacing.rowInset
                Layout.rightMargin: Config.spacing.rowInset
                Layout.bottomMargin: root.verticalPadding
                ratesAvailable: root.traffic.physicalRatesAvailable
                downloadText: root.traffic.formatRate(root.traffic.rxBytesPerSecond)
                uploadText: root.traffic.formatRate(root.traffic.txBytesPerSecond)
            }
        }

        Repeater {
            model: connectedNetworks

            delegate: NetworkRow {
                networkState: root.networkState
                traffic: root.traffic
                forcedDetailed: root.forcedDetailed
                onConnectRequested: (network, password) => root.networkState.wifi.connectSelectedNetwork(network, password)
                onDisconnectRequested: root.networkState.wifi.disconnectWifi()
                required property var modelData
                required property int index
                Layout.fillWidth: true
                network: modelData
                showTrafficMetrics: !root.networkState.wired.connected && index === 0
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

        Text {
            visible: connectedNetworks.length === 0 && !root.networkState.wired.connected
            text: qsTr("No current connection")
            color: Config.styling.text2
            font.pixelSize: 12
        }
    }

}
