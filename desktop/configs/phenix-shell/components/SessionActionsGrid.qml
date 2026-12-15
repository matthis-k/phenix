import QtQuick
import QtQuick.Layouts
import qs.services
import "../services/domains" as Model
import "../style/Phenix/Style" as UI

ColumnLayout {
    id: root
    objectName: "sessionActionsGrid"
    required property Model.SessionState session
    signal operationRequested(string operation)

    function cancelConfirmation(): bool {
        return confirmation.cancelConfirmation();
    }

    function dismissConfirmation(): void {
        confirmation.cancelConfirmation();
    }

    onVisibleChanged: {
        if (!visible)
            dismissConfirmation();
    }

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

    readonly property SessionConfirmation sessionConfirmation: SessionConfirmation {
        id: confirmation
        scope: root
    }

    ControlGroup {
        id: actions
        Layout.fillWidth: true

        property list<UI.Intent> declarations: [
                UI.Intent { key: "lock"; label: qsTr("Lock Session"); icon: "system-lock-screen-symbolic"; fallbackIcon: "object-locked-symbolic"; accent: Config.styling.info },
                UI.Intent { key: "logout"; label: qsTr("Log out"); icon: "system-log-out-symbolic"; accent: Config.colors.yellow; requiresConfirmation: true },
                UI.Intent { key: "hibernate"; label: qsTr("Hibernate"); icon: "system-suspend-hibernate-symbolic"; fallbackIcon: "weather-clear-night-symbolic"; accent: Config.colors.sapphire; requiresConfirmation: true },
                UI.Intent { key: "reboot"; label: qsTr("Restart"); icon: "system-reboot-symbolic"; accent: Config.colors.peach; requiresConfirmation: true },
                UI.Intent { key: "shutdown"; label: qsTr("Shut down"); icon: "system-shutdown-symbolic"; accent: Config.colors.red; requiresConfirmation: true }
        ]

        Repeater {
            model: actions.declarations
            delegate: SessionIntentButton {
                coordinator: root.sessionConfirmation
                blocked: root.session.busy
                working: root.session.busy && root.session.pendingOperation === operation
                onRequested: operation => root.operationRequested(operation)
            }
        }
    }

    Text {
        Layout.fillWidth: true
        visible: root.session.lastError !== ""
        text: root.session.lastError
        color: Config.styling.critical
        font.pixelSize: 12
        wrapMode: Text.Wrap
    }
}
