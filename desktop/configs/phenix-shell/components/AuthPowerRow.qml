import QtQuick
import QtQuick.Layouts
import "../style/Phenix/Style" as UI

ColumnLayout {
    id: root

    required property var theme
    property bool canHibernate: false
    property bool canRestart: false
    property bool canShutdown: false
    property bool busy: false
    readonly property string pendingAction: confirmation.pendingButton?.operation ?? ""
    property string status: ""
    signal confirmed(string operation)

    spacing: theme.layout.gap("pair")
    visible: canHibernate || canRestart || canShutdown || status !== ""
    Accessible.role: Accessible.Grouping
    Accessible.name: qsTr("Session power")

    function cancelConfirmation(): bool {
        return confirmation.cancelConfirmation();
    }

    readonly property SessionConfirmation sessionConfirmation: SessionConfirmation {
        id: confirmation
        scope: root
    }

    JoinedRow {
        id: actions
        Layout.fillWidth: true
        visible: root.canHibernate || root.canRestart || root.canShutdown

        property list<UI.Intent> declarations: [
            UI.Intent { key: "Hibernate"; label: qsTr("Hibernate"); icon: "system-suspend-hibernate-symbolic"; fallbackIcon: "weather-clear-night-symbolic"; accent: root.theme.sapphire; visible: root.canHibernate; requiresConfirmation: true },
            UI.Intent { key: "Reboot"; label: qsTr("Restart"); icon: "system-reboot-symbolic"; accent: root.theme.peach; visible: root.canRestart; requiresConfirmation: true },
            UI.Intent { key: "PowerOff"; label: qsTr("Shut down"); icon: "system-shutdown-symbolic"; accent: root.theme.red; visible: root.canShutdown; requiresConfirmation: true }
        ]

        Repeater {
            model: actions.declarations
            delegate: LockSessionIconButton {
                id: button
                required property UI.Intent modelData
                objectName: {
                    switch (operation) {
                    case "Hibernate": return "authRequestHibernate";
                    case "Reboot": return "authRequestRestart";
                    default: return "authRequestShutdown";
                    }
                }
                Layout.fillWidth: true
                Layout.preferredWidth: 1
                theme: root.theme
                intent: modelData
                coordinator: root.sessionConfirmation
                blocked: root.busy
                onRequested: operation => root.confirmed(operation)
            }
        }
    }

    Text {
        Layout.fillWidth: true
        visible: text !== ""
        text: root.status
        color: root.theme.subtext1
        wrapMode: Text.Wrap
        textFormat: Text.PlainText
    }
}
