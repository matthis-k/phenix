pragma ComponentBehavior: Bound
import QtQml
import Quickshell.Io

// Per-request worker: an old process exiting after cancel cannot publish into
// a newer search. Wait for exit so empty results differ from command failure.
StreamingBackendBase {
    id: root
    property var worker: null
    property int processTimeoutMs: 1800

    // A backend with a second way to search overrides these two and uses
    // stopCommand() and runCommand() for the first.
    function cancelSearch(query, generation) { root.stopCommand(); }
    function resultsAsync(query, callback) { root.runCommand(query, callback); }

    function stopCommand() {
        const old = root.worker;
        root.worker = null;
        if (old) old.stop();
        root.activeQuery = "";
        root.activeGeneration = 0;
    }

    function buildCommand(queryText) { return []; }
    function parseOutput(text, queryText) { return []; }

    function runCommand(query, callback) {
        if (root.worker) root.stopCommand();
        const text = root.queryText(query);
        const command = text ? root.buildCommand(text) : [];
        if (!command.length) {
            if (callback) callback({ op: "reset", items: [] });
            return;
        }

        root.beginSearch(text, 0);
        const instance = workerComponent.createObject(root, {
            argv: command,
            onResult: (source, output, error) => {
                if (root.worker !== source) return;
                root.worker = null;
                root.finishSearch(text, root.activeGeneration);
                if (callback) callback({ op: "reset", error: error, items: error ? [] : root.parseOutput(output, text) });
            }
        });
        if (!instance) {
            root.finishSearch(text, root.activeGeneration);
            if (callback) callback({ op: "reset", error: "worker-unavailable", items: [] });
            return;
        }
        root.worker = instance;
        instance.start();
    }

    property Component workerComponent: Component {
        QtObject {
            id: invocation
            required property var argv
            required property var onResult
            property bool finished: false
            function start() {
                deadline.start();
                process.exec({ command: argv });
            }
            function stop() {
                if (finished) return;
                finished = true;
                deadline.stop();
                process.running = false;
                destroy();
            }
            function publish(error) {
                if (finished) return;
                const text = process.stdout.text;
                const done = onResult;
                stop();
                done(invocation, text, error);
            }
            property Timer deadline: Timer {
                interval: root.processTimeoutMs
                onTriggered: invocation.publish("search-timeout")
            }
            property Process process: Process {
                stdout: StdioCollector { waitForEnd: true }
                onExited: (exitCode, status) => invocation.publish(exitCode === 0 && status === 0 ? "" : "search-failed")
            }
        }
    }
}
