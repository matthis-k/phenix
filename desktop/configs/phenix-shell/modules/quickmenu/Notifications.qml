import QtQuick
import QtQuick.Layouts

import qs.services
import qs.components

DashboardPage {
    id: root

    title: qsTr("Notifications")
    accentRole: "notifications"
    subtitle: NotificationCenter.doNotDisturbEnabled ? qsTr("Toasts paused") : ""
    fillHeight: true
    headerAccessory: Component {
        SemanticRow {

            Text {
                text: qsTr("Do Not Disturb")
                color: Config.styling.text1
                font.pixelSize: 12
                font.bold: true
            }

            DashboardToggleSwitch {
                Accessible.name: qsTr("Do Not Disturb")
                accentColor: root.accentColor
                checked: NotificationCenter.doNotDisturbEnabled
                onToggled: NotificationCenter.setDoNotDisturb(checked)
            }
        }
    }

    SemanticRow {
        visible: NotificationCenter.count > 0
        Layout.fillWidth: true

        InfoRow {
            Layout.fillWidth: true
            iconName: NotificationCenter.hasCritical ? "dialog-warning-symbolic"
                : NotificationCenter.doNotDisturbEnabled
                    ? "notifications-disabled-symbolic" : "notifications-symbolic"
            iconColor: root.accentColor
            labelColor: iconColor
            label: qsTr("Current notifications")
            value: String(NotificationCenter.count)
            valueColor: iconColor
        }

        ConfirmSmallButton {
            enabled: NotificationCenter.count > 0
            text: qsTr("Clear all")
            confirmText: qsTr("Confirm clear")
            onConfirmed: NotificationCenter.clearAll()
        }
    }

    NotificationFeed {
        Layout.fillWidth: true
        Layout.fillHeight: true
        detailed: true
    }
}
