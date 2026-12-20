import QtQuick
import QtQuick.Layouts
import QtQuick.Controls.Basic
import Quickshell
import "../../../services/domains" as Model

import qs.services
import qs.components
import qs.animations as Animations

DashboardRowCard {
    id: rowRoot
    required property Model.NetworkDomain networkState
    required property Model.TrafficState traffic
    readonly property var presentation: rowRoot.networkState.wifi.describeNetwork(network)
    heading: header

    signal connectRequested(var selectedNetwork, string password)
    signal disconnectRequested()

    required property var network
    property var interactionState: null
    property int contentWidth: 320
    property bool showTrafficMetrics: false
    property int rowHeight: 36
    property int iconSlotWidth: 28
    property int itemIconSize: 22
    property int itemTextSize: 16
    property int itemSubtextSize: 12
    property int iconTextGap: Config.spacing.inlineGap
    property int horizontalPadding: Config.spacing.rowInset
    property int verticalPadding: Config.spacing.itemStack

    readonly property bool hasNetwork: !!network
    readonly property string rowKey: rowRoot.interactionState && rowRoot.network
        ? String(rowRoot.interactionState.networkKey(rowRoot.network) || "")
        : ""
    readonly property bool interactionExpanded: rowRoot.interactionState && rowRoot.rowKey !== ""
        ? rowRoot.interactionState.interactiveNetworkKey === rowRoot.rowKey
        : false
    required property bool forcedDetailed
    readonly property bool localDetailed: rowRoot.interactionState && rowRoot.hasNetwork
        ? rowRoot.interactionState.detailsExpandedFor(rowRoot.network)
        : false
    readonly property bool detailed: rowRoot.forcedDetailed || rowRoot.localDetailed
    // Retain diagnostic text through a collapse. Password/action controls
    // still follow the live interaction state, not this presentation flag.
    property bool heldDiagnostics: detailed
    onDetailedChanged: {
        if (detailed || details.progress <= 0 || interactionExpanded)
            heldDiagnostics = detailed;
    }
    readonly property bool detailExpanded: rowRoot.interactionExpanded || rowRoot.detailed
    readonly property var activeInterface: rowRoot.networkState.interfaces.active
    readonly property bool showPasswordInput: rowRoot.interactionExpanded && rowRoot.interactionState
        ? !!rowRoot.interactionState.interactiveShowPasswordInput
        : false
    readonly property string passwordText: rowRoot.interactionExpanded && rowRoot.interactionState
        ? String(rowRoot.interactionState.interactivePasswordText || "")
        : ""
    readonly property string errorText: rowRoot.interactionExpanded && rowRoot.interactionState
        ? String(rowRoot.interactionState.interactiveErrorText || "")
        : ""

    implicitWidth: contentWidth
    height: implicitHeight

    onHasNetworkChanged: {
        if (!hasNetwork && interactionExpanded && interactionState)
            interactionState.unlockInteraction();
    }

    function toggleLocalDetails() {
        if (rowRoot.forcedDetailed)
            return;
        if (rowRoot.interactionState && rowRoot.hasNetwork)
            rowRoot.interactionState.toggleDetailsFor(rowRoot.network);
    }

    function attemptConnect() {
        if (!hasNetwork) {
            if (rowRoot.interactionState)
                rowRoot.interactionState.unlockInteraction();
            return;
        }

        if (rowRoot.interactionState) {
            rowRoot.interactionState.lockInteractionFor(network);
            rowRoot.interactionState.interactiveErrorText = "";
        }

        if (network.connected)
            return;

        if (!rowRoot.networkState.wifi.needsPassword(network)) {
            rowRoot.connectRequested(network, "");
            return;
        }

        if (rowRoot.interactionState)
            rowRoot.interactionState.interactiveShowPasswordInput = true;

        if (rowRoot.interactionState && !rowRoot.interactionState.interactivePasswordText.length) {
            rowRoot.interactionState.interactiveErrorText = qsTr("Password required");
            return;
        }

        rowRoot.connectRequested(
            network,
            rowRoot.interactionState ? rowRoot.interactionState.interactivePasswordText : "");
    }

    Connections {
        target: rowRoot.networkState.wifi

        function onConnectedSsidChanged() {
            if (rowRoot.interactionExpanded
                    && rowRoot.hasNetwork
                    && rowRoot.networkState.wifi.connectedSsid === rowRoot.network.ssid
                    && rowRoot.interactionState) {
                rowRoot.interactionState.interactiveErrorText = "";
                rowRoot.interactionState.interactivePasswordText = "";
                rowRoot.interactionState.interactiveShowPasswordInput = false;
            }
        }
    }

    DashboardListRow {
        id: header
        minimumRowHeight: rowRoot.rowHeight
        objectName: rowRoot.network?.connected ? "connectedNetworkRow" : "availableNetworkRow"
        active: !!rowRoot.network?.connected
        accentColor: active ? Config.colors.blue : Config.styling.activeIndicator
        fillOpacity: active ? 0.12 : Config.behaviour.hoverBgOpacity
        iconName: rowRoot.networkState.wifi.wifiIconName(rowRoot.network)
        iconColor: rowRoot.hasNetwork && rowRoot.network.connected
            ? rowRoot.networkState.wifi.accent
            : Config.styling.text1
        title: rowRoot.presentation.title
        subtitle: rowRoot.presentation.subtitle
        status: rowRoot.presentation.status
        statusColor: rowRoot.hasNetwork && rowRoot.network.connected
            ? Config.colors.blue
            : Config.styling.text1
        iconSlotWidth: rowRoot.iconSlotWidth
        iconSize: rowRoot.itemIconSize
        titleSize: rowRoot.itemTextSize
        subtitleSize: rowRoot.itemSubtextSize
        horizontalPadding: rowRoot.horizontalPadding
        verticalPadding: rowRoot.verticalPadding
        contentSpacing: rowRoot.iconTextGap
        accessory: Component {
            DashboardDetailToggle {
                detailed: rowRoot.detailed
                forcedDetailed: rowRoot.forcedDetailed
                localDetailed: rowRoot.localDetailed
                subject: rowRoot.hasNetwork
                    ? (rowRoot.network.ssid || qsTr("network"))
                    : qsTr("network")
                onToggleRequested: rowRoot.toggleLocalDetails()
            }
        }

        onClicked: {
            if (rowRoot.interactionExpanded && rowRoot.interactionState)
                rowRoot.interactionState.unlockInteraction();
            else if (rowRoot.hasNetwork && rowRoot.interactionState)
                rowRoot.interactionState.lockInteractionFor(rowRoot.network);
        }
    }

    Expander {
        id: details
        Layout.fillWidth: true
        expanded: rowRoot.detailExpanded
        restoreFocusTo: header
        onProgressChanged: {
            if (progress <= 0 && !rowRoot.detailed)
                rowRoot.heldDiagnostics = false;
        }

        DashboardRowBody {
            width: parent.width
            height: implicitHeight

            NetworkRadioSummary {
                wifi: rowRoot.networkState.wifi
                Layout.fillWidth: true
                network: rowRoot.network
            }

            InfoRow {
                Layout.fillWidth: true
                visible: rowRoot.heldDiagnostics && rowRoot.network.connected && !!rowRoot.activeInterface
                iconName: "network-server-symbolic"
                label: qsTr("Interface")
                value: rowRoot.activeInterface ? rowRoot.activeInterface.name : ""
            }

            InfoRow {
                Layout.fillWidth: true
                visible: rowRoot.heldDiagnostics && rowRoot.network.connected
                    && !!rowRoot.activeInterface && rowRoot.activeInterface.mac !== ""
                iconName: "network-server-symbolic"
                label: qsTr("Interface MAC")
                value: rowRoot.activeInterface ? rowRoot.activeInterface.mac : ""
            }

            InfoRow {
                Layout.fillWidth: true
                visible: rowRoot.heldDiagnostics && rowRoot.network.connected && !!rowRoot.activeInterface
                iconName: "dialog-information-symbolic"
                label: qsTr("Link state / MTU")
                value: rowRoot.activeInterface
                    ? `${rowRoot.activeInterface.state} · ${rowRoot.activeInterface.mtu}`
                    : ""
            }

            InfoRow {
                Layout.fillWidth: true
                visible: rowRoot.heldDiagnostics && rowRoot.network.connected
                    && !!rowRoot.activeInterface && rowRoot.activeInterface.ipv4.length > 0
                iconName: "network-server-symbolic"
                label: qsTr("IPv4")
                value: rowRoot.activeInterface
                    ? rowRoot.networkState.interfaces.formatAddresses(rowRoot.activeInterface.ipv4)
                    : ""
            }

            InfoRow {
                Layout.fillWidth: true
                visible: rowRoot.heldDiagnostics && rowRoot.network.connected
                    && !!rowRoot.activeInterface && rowRoot.activeInterface.ipv6.length > 0
                iconName: "network-server-symbolic"
                label: qsTr("IPv6")
                value: rowRoot.activeInterface
                    ? rowRoot.networkState.interfaces.formatAddresses(rowRoot.activeInterface.ipv6)
                    : ""
            }

            InfoRow {
                Layout.fillWidth: true
                visible: rowRoot.heldDiagnostics && rowRoot.network.connected
                iconName: "network-transmit-receive-symbolic"
                label: qsTr("Connectivity")
                value: rowRoot.networkState.connectivityLabel(rowRoot.networkState.connectivity)
            }

            InfoRow {
                Layout.fillWidth: true
                visible: rowRoot.heldDiagnostics && rowRoot.network.connected
                    && rowRoot.networkState.interfaces.lastError !== ""
                iconName: "dialog-warning-symbolic"
                label: qsTr("Diagnostics")
                value: rowRoot.networkState.interfaces.lastError
                valueColor: Config.styling.warning
            }

            InfoRow {
                Layout.fillWidth: true
                visible: rowRoot.heldDiagnostics && String(rowRoot.network.bssid || "") !== ""
                iconName: "network-server-symbolic"
                label: qsTr("BSSID")
                value: String(rowRoot.network.bssid || "")
            }

            PlainTextField {
                id: passwordField
                Layout.fillWidth: true
                visible: rowRoot.showPasswordInput
                text: rowRoot.passwordText
                placeholderText: qsTr("Wi-Fi password")
                echoMode: TextInput.Password
                onTextEdited: {
                    if (!rowRoot.interactionExpanded)
                        return;
                    rowRoot.interactionState.interactivePasswordText = text;
                    if (text.length > 0)
                        rowRoot.interactionState.interactiveErrorText = "";
                }
                onAccepted: {
                    if (rowRoot.interactionExpanded)
                        rowRoot.attemptConnect();
                }
            }

            Text {
                Layout.fillWidth: true
                visible: rowRoot.errorText !== ""
                text: rowRoot.errorText
                color: Config.styling.critical
                font.pixelSize: 12
                wrapMode: Text.Wrap
            }

            SemanticRow {
                group: SemanticRow.Compact
                Layout.fillWidth: true
                Layout.preferredHeight: visible ? 32 : 0
                implicitHeight: visible ? 32 : 0
                visible: rowRoot.interactionExpanded

                SmallButton {
                    treatment: rowRoot.network?.connected ? ActionButton.Outlined : ActionButton.Tonal
                    Layout.fillWidth: true
                    text: rowRoot.hasNetwork && rowRoot.network.connected
                        ? qsTr("Disconnect")
                        : qsTr("Connect")
                    onClicked: {
                        if (!rowRoot.hasNetwork) {
                            if (rowRoot.interactionState)
                                rowRoot.interactionState.unlockInteraction();
                            return;
                        }

                        if (rowRoot.network.connected)
                            rowRoot.disconnectRequested();
                        else
                            rowRoot.attemptConnect();
                    }
                }
            }
        }
    }

    NetworkMetricsRow {
        visible: rowRoot.showTrafficMetrics
        Layout.fillWidth: true
        Layout.leftMargin: rowRoot.horizontalPadding
        Layout.rightMargin: rowRoot.horizontalPadding
        Layout.bottomMargin: rowRoot.verticalPadding
        ratesAvailable: rowRoot.traffic.physicalRatesAvailable
        downloadText: rowRoot.traffic.formatRate(rowRoot.traffic.rxBytesPerSecond)
        uploadText: rowRoot.traffic.formatRate(rowRoot.traffic.txBytesPerSecond)
    }


}
