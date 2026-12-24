pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Templates as Templates

// Attach to any AbstractButton. The caller chooses its face and layout while
// the library owns confirmation and its visual/accessibility presentation.
Item {
    id: interaction

    required property Templates.AbstractButton button
    required property Intent intent
    property SessionConfirmation coordinator: null
    property bool blocked: false
    property bool working: false
    signal requested(string key)

    readonly property bool armed: coordinator?.pendingButton === button
    readonly property bool available: intent.enabled && !blocked && (!intent.requiresConfirmation || !!coordinator)

    property string displayIcon: intent.icon
    property string fallbackIcon: intent.fallbackIcon
    property string accessibleName: intent.label
    property string accessibleDescription: ""
    property string tooltip: intent.label
    property bool highlighted: false

    // Only things the user sees belong here. Commands are handled by the
    // click/confirmation connections, never by entering a QML State.
    states: [
        State {
            name: "working"
            when: interaction.working
            PropertyChanges {
                interaction.displayIcon: "view-refresh-symbolic"
                interaction.tooltip: qsTr("Working…")
            }
        },
        State {
            name: "armed"
            when: interaction.armed && !interaction.working
            PropertyChanges {
                interaction.displayIcon: "emblem-ok-symbolic"
                interaction.fallbackIcon: ""
                interaction.accessibleName: qsTr("Confirm %1").arg(interaction.intent.label)
                interaction.accessibleDescription: qsTr("Activate again to confirm. Press Escape to cancel.")
                interaction.tooltip: qsTr("Activate again: %1").arg(interaction.intent.label)
                interaction.highlighted: true
            }
        }
    ]

    function dispatch() {
        if (!available || !button.enabled || !button.visible)
            return;
        if (typeof intent.run === "function")
            intent.run();
        else
            requested(intent.key);
    }

    Keys.onPressed: event => interaction.coordinator?.handleReturn(interaction.button, event, true)
    Keys.onReleased: event => interaction.coordinator?.handleReturn(interaction.button, event, false)

    Connections {
        target: interaction.button
        function onPressed() { interaction.coordinator?.notePress(interaction.button); }
        function onClicked() {
            if (!interaction.available)
                return;
            if (interaction.intent.requiresConfirmation)
                interaction.coordinator.activate(interaction.button);
            else
                interaction.dispatch();
        }
    }

    Connections {
        target: interaction.coordinator
        function onConfirmed(button) {
            if (button === interaction.button)
                interaction.dispatch();
        }
    }
}
