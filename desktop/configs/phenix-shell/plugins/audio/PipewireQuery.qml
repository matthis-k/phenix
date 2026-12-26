import QtQml
import qs.services

QtObject {
    id: root
    required property var nodes
    readonly property var tracer: Logger.scope("audio.pipewireQuery", { category: "audio" })
    readonly property var prof: Profiler.scope("audio.pipewireQuery", { category: "audio" })

    function rawNodeById(id) {
        root.tracer.trace("rawNodeById", function() { return { id: id } });
        for (const node of root.nodes || []) {
            if (node.id === id || String(node.id) === String(id))
                return node;
        }
        return null;
    }
}
