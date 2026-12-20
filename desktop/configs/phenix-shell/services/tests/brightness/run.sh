#!/usr/bin/env bash
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
services=$(cd "$here/../.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp"/{Quickshell/Io,qs/services,tests}
cp "$services/Brightness.qml" "$tmp/qs/services/"
cp "$here"/{Process,StdioCollector}.qml "$tmp/Quickshell/Io/"
cp "$here/Fixture.qml" "$tmp/qs/services/"
cat > "$tmp/qs/services/Config.qml" <<'QML'
pragma Singleton
import QtQml
QtObject {
    readonly property var styling: ({
        primaryAccent: "#89b4fa",
        text1: "#cdd6f4",
        text2: "#bac2de"
    })
    readonly property var colors: ({ yellow: "#f9e2af" })
}
QML
cat > "$tmp/qs/services/Logger.qml" <<'QML'
pragma Singleton
import QtQml
QtObject {
    function scope() {
        return { trace: function() {}, debug: function() {}, info: function() {},
            warn: function() {}, error: function() {} };
    }
}
QML
cat > "$tmp/qs/services/Profiler.qml" <<'QML'
pragma Singleton
import QtQml
QtObject {
    function scope() {
        return { fn: function(name, callback) { return callback; } };
    }
}
QML
cat > "$tmp/Quickshell/qmldir" <<'QML'
module Quickshell
Singleton 1.0 Singleton.qml
QML
printf 'import QtQuick\nItem {}\n' > "$tmp/Quickshell/Singleton.qml"
cat > "$tmp/Quickshell/Io/qmldir" <<'QML'
module Quickshell.Io
Process 1.0 Process.qml
StdioCollector 1.0 StdioCollector.qml
FileView 1.0 FileView.qml
QML
cat > "$tmp/Quickshell/Io/FileView.qml" <<'QML'
import QtQml
QtObject {
    property string path
    property bool watchChanges
    property bool printErrors
    signal fileChanged()
    signal loadFailed(int error)
    signal loaded()
    function reload() {}
    function text() { return ""; }
}
QML
{ echo 'module qs.services'; for type in Brightness Fixture Config Logger Profiler; do
    echo "singleton $type 1.0 $type.qml"
done; } > "$tmp/qs/services/qmldir"
cp "$here/tst_brightness.qml" "$tmp/tests/"
imports=(-import "$tmp")
if [[ -n "${QMLTEST_IMPORT:-}" ]]; then
    imports+=(-import "$QMLTEST_IMPORT")
fi
QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software "${QMLTESTRUNNER:-qmltestrunner}" \
    "${imports[@]}" -input "$tmp/tests"
