import QtQml
import Quickshell

// One screen and the surfaces the plugins put on it.
Scope {
    id: root

    required property ShellScreen modelData
    readonly property ShellScreen screen: modelData
    // Surface by plugin ID. Absent plugins are missing here, so read
    // `host.surfaces.other ?? null` and work without it.
    property var surfaces: ({})

    Component.onCompleted: {
        const created = {};
        for (const plugin of Shell.plugins) {
            if (plugin.surface)
                created[plugin.pluginId] = plugin.surface.createObject(root, { host: root });
        }
        surfaces = created;
    }
}
