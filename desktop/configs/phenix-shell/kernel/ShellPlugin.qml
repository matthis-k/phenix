import QtQml
import Quickshell

// What a plugin's Plugin.qml is. Objects inside it live as long as the shell,
// such as its IPC targets.
Scope {
    // The name in the plugin list, set by Plugins.qml.
    required property string pluginId
    // Created once per screen with that screen's `host`. Its root object is
    // the plugin's surface, which other plugins find as `host.surfaces[pluginId]`.
    property Component surface: null
    // What the plugin adds to others: slot name to a list of objects. The
    // plugin or service that reads a slot says what those objects are.
    property var slots: ({})
}
