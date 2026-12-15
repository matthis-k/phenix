import QtQuick

// A portable declaration of content and intent. No application services.
QtObject {
    required property string key
    required property string label
    property string icon: ""
    property string fallbackIcon: ""
    property color accent: PhenixConfig.controlTheme.blue
    property bool requiresConfirmation: false
    property bool visible: true
    property bool enabled: true

    // Optional for ordinary QML buttons. If omitted, the binding emits
    // requested(key) for a parent to route through its own command boundary.
    property var run: null
}
