pragma ComponentBehavior: Bound
import QtQml
import Quickshell.Io

// Command is supplied by the user's trusted configuration, never by results.
// This is a protocol adapter, NOT a sandbox. No shell is inserted.
QtObject {
    id: root
    readonly property int version: 1
    required property string providerId
    required property string scope
    required property var command
    property int timeoutMs: 2000

    function searchAsync(request, publish) {
        const invocation = requestComponent.createObject(root, {
            argv: root.command.concat([JSON.stringify({ version: root.version, query: request.text, browse: request.browse })]),
            publish: publish
        });
        if (!invocation) throw new Error("Cannot start provider");
        invocation.start();
        return function() { invocation.cancel(); };
    }

    property Component requestComponent: Component {
        QtObject {
            id: invocation
            required property var argv
            required property var publish
            property bool finished: false
            property var response: null

            function start() {
                deadline.start();
                process.exec({ command: argv });
            }
            function cancel() {
                if (finished) return;
                finished = true;
                deadline.stop();
                process.running = false;
                destroy();
            }
            function finish(result) {
                if (finished) return;
                const callback = publish;
                cancel();
                callback(result);
            }
            function readLine(line) {
                if (finished || !line.trim()) return;
                if (response || line.length > 65536) {
                    finish({ error: "invalid-response", nodes: [] });
                    return;
                }
                try {
                    const value = JSON.parse(line);
                    if (value.version !== root.version || !Array.isArray(value.nodes))
                        throw new Error("Invalid response");
                    response = { nodes: value.nodes };
                } catch (_) {
                    finish({ error: "invalid-response", nodes: [] });
                }
            }

            property Timer deadline: Timer {
                interval: Math.max(100, Math.min(10000, root.timeoutMs))
                onTriggered: invocation.finish({ error: "timed-out", nodes: [] })
            }
            property Process process: Process {
                stdout: SplitParser { onRead: line => invocation.readLine(line) }
                onExited: (code, status) => invocation.finish(code === 0 && status === 0 && invocation.response
                    ? invocation.response : { error: "process-failed", nodes: [] })
            }
        }
    }
}
