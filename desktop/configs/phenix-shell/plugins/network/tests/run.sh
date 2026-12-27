#!/usr/bin/env bash
# The login page notice with recorded commands instead of a network.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp"/{Quickshell/Io,qs/plugins/network,tests}
cp "$here/../NetworkSignIn.qml" "$tmp/qs/plugins/network/"
cp "$here/tst_sign_in.qml" "$tmp/tests/"
cat > "$tmp/Quickshell/Io/Commands.qml" <<'QML'
pragma Singleton
import QtQml
QtObject {
    property var calls: []
    property var notice
    property string property: ""
}
QML
cat > "$tmp/Quickshell/Io/Process.qml" <<'QML'
import QtQuick
Item {
    id: process
    property var stdout
    property bool running: false
    signal exited(int exitCode)
    function finish() {
        running = false;
        exited(0);
    }
    function exec(options) {
        Commands.calls = Commands.calls.concat([options.command]);
        // A notification stays until someone acts on it.
        if (options.command[0] === "notify-send") {
            running = true;
            Commands.notice = process;
            return;
        }
        Qt.callLater(() => {
            if (process.stdout)
                process.stdout.text = Commands.property;
            process.exited(0);
        });
    }
}
QML
printf 'import QtQml\nQtObject { property bool waitForEnd; property string text }\n' > "$tmp/Quickshell/Io/StdioCollector.qml"
printf 'import QtQml\nQtObject { signal read(string data) }\n' > "$tmp/Quickshell/Io/SplitParser.qml"
cat > "$tmp/Quickshell/Io/qmldir" <<'QML'
module Quickshell.Io
singleton Commands 1.0 Commands.qml
Process 1.0 Process.qml
StdioCollector 1.0 StdioCollector.qml
SplitParser 1.0 SplitParser.qml
QML
imports=(-import "$tmp")
if [[ -n "${QMLTEST_IMPORT:-}" ]]; then
    imports+=(-import "$QMLTEST_IMPORT")
fi
QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software "${QMLTESTRUNNER:-qmltestrunner}" \
    "${imports[@]}" -input "$tmp/tests"
