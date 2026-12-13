import QtQuick
import QtQuick.Layouts
import Quickshell

import qs.services
import qs.components

ColumnLayout {
    id: root

    property QtObject interactionState: null
    property var connectedNetworks: []
    property int contentWidth: 320
    property int itemSpacing: Config.spacing.itemStack
    property int rowHeight: 36
    property int iconSlotWidth: 28
    property int itemIconSize: 22
    property int itemTextSize: 16
    property int itemSubtextSize: 12
    property int iconTextGap: Config.spacing.rowContentGap
    property int horizontalPadding: Config.spacing.rowInset
    property int verticalPadding: Config.spacing.itemStack
    readonly property var activeInterface: {
        const _ = NetworkInterfaces.revision;
        return NetworkInterfaces.activeInterface();
    }

    spacing: 0

    DashboardSection {
        id: connectedSection
        Layout.fillWidth: true
        title: qsTr("Current connection")
        showDetailToggle: NetworkService.hasWiredConnection

        DashboardRowCard {
            Layout.fillWidth: true
            visible: NetworkService.hasWiredConnection
            heading: wiredHeading

            DashboardListRow {
                Layout.fillWidth: true
                id: wiredHeading
                active: true
                accentColor: Config.colors.blue
                fillOpacity: 0.12
                iconName: "network-wired-symbolic"
                iconColor: Config.colors.blue
                title: NetworkService.wiredDeviceName || qsTr("Wired connection")
                subtitle: NetworkService.connectivity
                status: qsTr("Connected")
                statusColor: Config.colors.blue
                iconSlotWidth: root.iconSlotWidth
                iconSize: root.itemIconSize
                titleSize: root.itemTextSize
                subtitleSize: root.itemSubtextSize
                horizontalPadding: root.horizontalPadding
                verticalPadding: root.verticalPadding
                contentSpacing: root.iconTextGap
                accessory: Component {
                    SmallButton {
                        text: qsTr("Disconnect")
                        accessibleName: qsTr("Disconnect wired connection")
                        onClicked: NetworkService.disconnectWired()
                    }
                }
            }

            ColumnLayout {
                Layout.fillWidth: true
                visible: connectedSection.detailed && !!root.activeInterface
                Layout.leftMargin: root.horizontalPadding
                Layout.rightMargin: root.horizontalPadding
                Layout.topMargin: Config.spacing.xxs
                Layout.bottomMargin: root.verticalPadding
                spacing: Config.spacing.xxs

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
                        ? NetworkInterfaces.formatAddresses(root.activeInterface.ipv4)
                        : ""
                }

                InfoRow {
                    Layout.fillWidth: true
                    visible: !!root.activeInterface && root.activeInterface.ipv6.length > 0
                    iconName: "network-server-symbolic"
                    label: qsTr("IPv6")
                    value: root.activeInterface
                        ? NetworkInterfaces.formatAddresses(root.activeInterface.ipv6)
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
                Layout.leftMargin: root.horizontalPadding
                Layout.rightMargin: root.horizontalPadding
                Layout.bottomMargin: root.verticalPadding
                downloadRate: Stats.rxBytesPerSecond
                uploadRate: Stats.txBytesPerSecond
            }
        }

        Repeater {
            model: connectedNetworks

            delegate: NetworkRow {
                required property var modelData
                required property int index
                Layout.fillWidth: true
                network: modelData
                showTrafficMetrics: !NetworkService.hasWiredConnection && index === 0
                interactionState: root.interactionState
                contentWidth: root.contentWidth
                itemSpacing: root.itemSpacing
                rowHeight: root.rowHeight
                iconSlotWidth: root.iconSlotWidth
                itemIconSize: root.itemIconSize
                itemTextSize: root.itemTextSize
                itemSubtextSize: root.itemSubtextSize
                iconTextGap: root.iconTextGap
                horizontalPadding: root.horizontalPadding
                verticalPadding: root.verticalPadding
            }
        }

        Text {
            visible: connectedNetworks.length === 0 && !NetworkService.hasWiredConnection
            text: qsTr("No current connection")
            color: Config.styling.text2
            font.pixelSize: 12
        }
    }

}
