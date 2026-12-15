import QtQuick
import QtQuick.Layouts
import "../style/Phenix/Style" as UI

// Shell chrome only; behavior and presentation semantics are portable.
ActionButton {
    id: control

    required property UI.Intent modelData
    required property UI.SessionConfirmation coordinator
    property bool blocked: false
    property bool working: false
    signal requested(string operation)

    readonly property string operation: modelData.key
    readonly property bool requiresConfirmation: modelData.requiresConfirmation
    readonly property bool confirming: interaction.armed
    readonly property string intentState: interaction.state
    objectName: "sessionAction:" + operation

    Layout.fillWidth: true
    Layout.preferredWidth: 1
    implicitHeight: 44
    text: modelData.label
    accentColor: modelData.accent
    enabled: interaction.available
    visible: modelData.visible
    active: interaction.highlighted
    roundedHighlight: true
    accessibleName: interaction.accessibleName
    accessibleDescription: interaction.accessibleDescription
    toolTipDelay: 420
    toolTipAccent: modelData.accent
    toolTipText: interaction.tooltip
    autoRepeat: false
    Keys.forwardTo: [interaction]

    UI.IntentBinding {
        id: interaction
        button: control
        intent: control.modelData
        coordinator: control.coordinator
        blocked: control.blocked
        working: control.working
        onRequested: key => control.requested(key)
    }

    contentItem: SessionActionIcon {
        objectName: "sessionActionGlyph"
        iconName: interaction.displayIcon
        fallbackIconName: interaction.fallbackIcon
        tint: control.modelData.accent
    }
}
