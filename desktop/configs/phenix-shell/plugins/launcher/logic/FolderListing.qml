import QtQml
import Quickshell.Io

// Reads one folder for one query and keeps its best matches. ls prints names in
// the order the file system returns them, without sorting or looking at each
// file, so results stream and the size of the folder costs little memory.
QtObject {
    id: root

    required property string query
    required property string folder
    property string filter: ""
    property int limit: 500

    // The best matches in display order: { name, isFolder, rank, key }.
    property var entries: []
    property int matchCount: 0
    property int hiddenCount: 0
    property bool complete: false
    property bool failed: false

    readonly property string wanted: filter.toLowerCase()
    readonly property bool showHidden: filter.startsWith(".")
    property bool changed: false

    // Emitted while names still arrive, and once more when complete.
    signal updated()

    // ls marks folders with a trailing slash. A second pass prints links to
    // folders with a leading one, because only that needs to follow each link.
    readonly property string script: 'ls -AUp --zero -- "$1" || exit; '
        + 'exec find "$1" -mindepth 1 -maxdepth 1 -type l -xtype d -printf "/%f\\0"'

    function start() {
        progress.start();
        reader.exec({ command: ["sh", "-c", root.script, "sh", root.folder] });
    }

    function rankOf(key) {
        if (!root.wanted) return 0;
        const at = key.indexOf(root.wanted);
        return at < 0 ? -1 : at > 0 ? 2 : key.length > root.wanted.length ? 1 : 0;
    }

    function before(a, b) {
        if (a.rank !== b.rank) return a.rank < b.rank;
        if (a.isFolder !== b.isFolder) return a.isFolder;
        return a.key < b.key;
    }

    function add(text) {
        const linkedFolder = text.startsWith("/");
        const isFolder = linkedFolder || text.endsWith("/");
        const name = linkedFolder ? text.slice(1) : isFolder ? text.slice(0, -1) : text;
        if (!name) return;
        if (name.startsWith(".") && !root.showHidden) {
            if (!linkedFolder) root.hiddenCount += 1;
            return;
        }
        const key = name.toLowerCase();
        const rank = root.rankOf(key);
        if (rank < 0) return;

        const list = root.entries;
        if (linkedFolder) {
            const listed = list.findIndex(entry => entry.name === name);
            if (listed >= 0) list.splice(listed, 1);
        } else {
            root.matchCount += 1;
        }
        const entry = { name, isFolder, rank, key };
        if (list.length >= root.limit && !root.before(entry, list[list.length - 1])) return;
        let low = 0, high = list.length;
        while (low < high) {
            const middle = (low + high) >> 1;
            if (root.before(entry, list[middle])) high = middle;
            else low = middle + 1;
        }
        list.splice(low, 0, entry);
        if (list.length > root.limit) list.pop();
        root.changed = true;
    }

    function finish(succeeded) {
        progress.stop();
        // ls also fails when it cannot read some of the names it printed.
        root.failed = !succeeded && !root.entries.length && !root.hiddenCount;
        root.complete = true;
        root.updated();
    }

    // Most folders are complete before the first tick and appear in one step.
    property Timer progress: Timer {
        interval: 40
        repeat: true
        onTriggered: {
            interval = 400;
            if (!root.changed) return;
            root.changed = false;
            root.updated();
        }
    }

    property Process reader: Process {
        stdout: SplitParser {
            splitMarker: "\u0000"
            onRead: text => root.add(text)
        }
        onExited: (exitCode, status) => root.finish(exitCode === 0 && status === 0)
    }
}
