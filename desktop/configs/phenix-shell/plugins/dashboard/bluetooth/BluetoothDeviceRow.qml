import QtQuick
import QtQuick.Layouts

import qs.animations as Animations
import qs.services
import qs.components

DashboardRowCard {
    id: root
    heading: header

    required property var device
    property QtObject interactionState: null
    property int contentWidth: 320
    property int rowHeight: 36
    property int iconSlotWidth: 28
    property int itemIconSize: 22
    property int itemTextSize: 16
    property int itemSubtextSize: 12
    property int iconTextGap: Config.spacing.rowContentGap
    property int horizontalPadding: Config.spacing.rowInset
    property int verticalPadding: Config.spacing.itemStack

    readonly property string currentAction: presentation.actionKey
    readonly property bool hasDevice: !!root.device
    required property bool forcedDetailed
    readonly property bool localDetailed: root.interactionState && root.hasDevice
        ? root.interactionState.detailsExpandedFor(root.device)
        : false
    readonly property bool detailed: root.forcedDetailed || root.localDetailed
    required property var presentation
    signal activateRequested()
    signal trustRequested()
    signal forgetRequested()

    onDeviceChanged: forgetButton?.cancelConfirmation()

    implicitWidth: root.contentWidth
    height: implicitHeight

    function toggleLocalDetails() {
        if (root.forcedDetailed)
            return;
        if (root.interactionState && root.hasDevice)
            root.interactionState.toggleDetailsFor(root.device);
    }

    DashboardListRow {
        id: header
        minimumRowHeight: root.rowHeight
        active: root.hasDevice && root.device.connected
        accentColor: root.hasDevice && root.device.connected
            ? Config.colors.blue
            : Config.styling.bluetooth
        fillOpacity: root.hasDevice && root.device.connected
            ? 0.12
            : Config.behaviour.hoverBgOpacity
        iconName: root.hasDevice ? root.device.icon : "bluetooth-symbolic"
        fallbackIconName: "bluetooth-symbolic"
        iconColor: root.hasDevice && root.device.connected
            ? Config.colors.blue
            : Config.styling.text0
        title: root.presentation.title
        subtitle: root.detailed ? (root.presentation.fullSubtitle ?? root.presentation.subtitle) : root.presentation.subtitle
        status: root.presentation.status
        statusColor: {
            if (root.presentation.waiting) return Config.colors.yellow;
            return root.device?.connected ? Config.colors.blue : Config.styling.text1;
        }
        iconSlotWidth: root.iconSlotWidth
        iconSize: root.itemIconSize
        titleSize: root.itemTextSize
        subtitleSize: root.itemSubtextSize
        horizontalPadding: root.horizontalPadding
        verticalPadding: root.verticalPadding
        contentSpacing: root.iconTextGap
        accessory: Component {
            SemanticRow {
                group: SemanticRow.Compact
                SmallButton {
                    treatment: root.device?.connected || root.device?.pairing
                        ? ActionButton.Outlined : ActionButton.Tonal
                    accentColor: Config.styling.bluetooth
                    enabled: root.presentation.canActivate
                    text: root.presentation.action
                    activationContext: [root.device, root.currentAction]
                    onStableClicked: root.activateRequested()
                }
                DashboardDetailToggle {
                    detailed: root.detailed
                    forcedDetailed: root.forcedDetailed
                    localDetailed: root.localDetailed
                    subject: root.presentation.detailTitle
                    onToggleRequested: root.toggleLocalDetails()
                }
            }
        }

        onClicked: root.toggleLocalDetails()
    }

    Expander {
        id: details
        Layout.fillWidth: true
        expanded: root.detailed
        restoreFocusTo: header

        DashboardRowBody {
            width: parent.width
            height: implicitHeight

            Text {
                Layout.fillWidth: true
                visible: details.presenting && root.hasDevice
                text: root.presentation.detail
                color: Config.styling.text2
                font.pixelSize: 12
                wrapMode: Text.Wrap
            }

            SemanticRow {
                group: SemanticRow.Compact
                Layout.fillWidth: true
                Layout.preferredHeight: 32
                visible: details.presenting && root.hasDevice
                    && (root.device.paired || root.device.bonded || root.device.trusted)

                SmallButton {
                    treatment: ActionButton.Outlined
                    visible: details.presenting
                        && root.hasDevice
                        && (root.device.paired || root.device.bonded || root.device.trusted)
                    text: root.hasDevice && root.device.trusted
                        ? qsTr("Untrust")
                        : qsTr("Trust")
                    onClicked: {
                        if (root.hasDevice)
                            root.trustRequested();
                    }
                }

                ConfirmSmallButton {
                    id: forgetButton
                    treatment: ActionButton.Outlined
                    visible: details.presenting
                        && root.hasDevice
                        && (root.device.paired || root.device.bonded)
                    text: qsTr("Forget")
                    confirmText: qsTr("Confirm forget")
                    onConfirmed: {
                        if (!root.hasDevice) {
                            if (root.interactionState)
                                root.interactionState.unlockInteraction();
                            return;
                        }

                        root.forgetRequested();
                        if (root.interactionState)
                            root.interactionState.unlockInteraction();
                    }
                }
            }
        }
    }
}
