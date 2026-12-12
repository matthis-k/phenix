import QtQuick
import QtQuick.Layouts
import qs.services

ColumnLayout {
    id: root

    spacing: Config.spacing.inlineGap
    Accessible.role: Accessible.Grouping
    Accessible.name: qsTr("Session")

    function actionLayout() {
        return actions.children.filter(item => item.operation !== undefined).map(item => ({
            operation: item.operation,
            visible: item.visible,
            width: item.width,
            height: item.height,
            confirmation: item.requiresConfirmation
        }));
    }

    component SessionAction: ConfirmActionButton {
        id: control

        required property string operation
        required property color optionColor
        readonly property bool working: SessionController.busy
            && SessionController.pendingOperation === control.operation
        property string iconName: "dialog-warning-symbolic"
        property string fallbackIconName: iconName

        Layout.fillWidth: true
        Layout.preferredWidth: 1
        implicitHeight: 44
        accentColor: optionColor
        enabled: !SessionController.busy

        active: confirming
        borderColor: confirming ? optionColor : "transparent"
        borderWidth: confirming ? 1 : 0
        accessibleName: control.confirming ? qsTr("Confirm %1").arg(control.text) : control.text
        toolTipText: control.working ? qsTr("Working…") : control.accessibleName
        onConfirmed: SessionController.execute(control.operation)

        contentItem: SessionActionIcon {
            iconName: control.working ? "view-refresh-symbolic"
                : control.confirming ? "emblem-ok-symbolic" : control.iconName
            fallbackIconName: control.confirming ? "object-select-symbolic" : control.fallbackIconName
            tint: control.optionColor
        }
    }

    SemanticRow {
        id: actions
        Layout.fillWidth: true

        SessionAction {
            operation: "lock"
            optionColor: Config.styling.info
            iconName: "system-lock-screen-symbolic"
            fallbackIconName: "object-locked-symbolic"
            text: qsTr("Lock Session")
            requiresConfirmation: false
        }

        SessionAction {
            Layout.fillWidth: true
            operation: "shutdown"
            optionColor: Config.colors.red
            iconName: "system-shutdown-symbolic"
            text: qsTr("Shutdown")
        }

        SessionAction {
            Layout.fillWidth: true
            operation: "reboot"
            optionColor: Config.colors.peach
            iconName: "system-reboot-symbolic"
            text: qsTr("Reboot")
        }

        SessionAction {
            Layout.fillWidth: true
            operation: "hibernate"
            optionColor: Config.colors.sapphire
            iconName: "system-suspend-hibernate-symbolic"
            fallbackIconName: "weather-clear-night-symbolic"
            text: qsTr("Hibernate")
        }

        SessionAction {
            Layout.fillWidth: true
            operation: "logout"
            optionColor: Config.colors.yellow
            iconName: "system-log-out-symbolic"
            text: qsTr("Logout")
        }
    }

    Text {
        Layout.fillWidth: true
        visible: SessionController.lastError !== ""
        text: SessionController.lastError
        color: Config.styling.critical
        font.pixelSize: 12
        wrapMode: Text.Wrap
    }
}
