pragma ComponentBehavior: Bound

import QtQml
import QtQuick.Templates as Templates

// Use with a checkable native control. Domain-backed toggles should display
// the last observation even if an asynchronous action is denied or delayed.
QtObject {
    id: interaction

    required property Templates.AbstractButton button
    required property bool observed
    signal changeRequested(bool requested)

    property bool _observe: true

    readonly property Binding observationBinding: Binding {
        target: interaction.button
        property: "checked"
        value: interaction.observed
        when: interaction._observe
    }

    readonly property Connections input: Connections {
        target: interaction.button
        function onToggled() {
            const requested = interaction.button.checked;
            if (requested !== interaction.observed)
                interaction.changeRequested(requested);
            // The native button sets checked on activation. Force the
            // observation to apply again even if its binding value is unchanged.
            interaction._observe = false;
            interaction._observe = true;
        }
    }
}
