#!/usr/bin/env bash
# Production NordVPN and VPN service QML with an in-process CLI boundary.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
services=$(cd "$here/../.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
ui="$tmp/qs/plugins/dashboard/network"
components="$tmp/qs/components"
mkdir -p "$tmp"/{Quickshell/Io,qs/services/domains,tests} "$ui" "$components"
cp "$services"/{NordVPN,VpnService,DashboardDomain,VpnCityDirectory}.qml "$tmp/qs/services/"
cp "$services"/{VpnCountryCode,VpnMapData}.js "$tmp/qs/services/"
cp "$services/domains"/{ToggleDomain,VpnDomain,TrafficState}.qml "$tmp/qs/services/domains/"
cp "$here"/{Process,StdioCollector}.qml "$tmp/Quickshell/Io/"
cp "$here"/Fixture.qml "$tmp/qs/services/"
cp "$services/../plugins/launcher/tests/wifi-connect/stubs/"{Logger,Profiler}.qml "$tmp/qs/services/"
cat > "$tmp/qs/services/Config.qml" <<'QML'
pragma Singleton
import QtQml
QtObject {
    readonly property var behaviour: ({ animation: { enabled: false } })
    readonly property var colors: ({ mauve: "#cba6f7", blue: "#89b4fa" })
    readonly property var controlTones: ({ control: "#313244", text: "#ffffff" })
    readonly property var styling: ({
        primaryAccent: "#89b4fa", good: "#a6e3a1", warning: "#f9e2af", critical: "#f38ba8",
        text0: "#ffffff", text1: "#cdd6f4", text2: "#bac2de",
        selectionText: "#11111b", selectionBackgroundActive: "#89b4fa",
        bg0: "#11111b", bg1: "#181825", bg2: "#1e1e2e", bg3: "#313244", bg4: "#45475a", bg5: "#585b70"
    })
}
QML

# Preserve VpnSection's relative domain import and use Qt layouts and buttons for shell controls.
cp "$services/../plugins/dashboard/network"/{NetworkMetricsRow.qml,Vpn*.qml,Vpn*.js} "$ui/"
cp "$services/../components/SemanticLabel.qml" "$components/"
printf 'module qs.components\nSemanticLabel 1.0 SemanticLabel.qml\n' > "$components/qmldir"
stub() {
    printf 'import QtQuick\nimport QtQuick.Layouts\nimport QtQuick.Controls.Basic\n%s\n' "$2" > "$components/$1.qml"
    printf '%s 1.0 %s.qml\n' "$1" "$1" >> "$components/qmldir"
}
stub SemanticColumn 'ColumnLayout { enum Group { TextPair } property int group }'
stub SemanticRow 'RowLayout { enum Group { Compact } property int group }'
stub ControlGroup 'RowLayout {}'
stub MarqueeLabel 'Text { property bool motionEnabled; elide: Text.ElideRight }'
stub Icon 'Item {
    property string iconName
    property color color
    property int implicitSize
    implicitWidth: implicitSize
    implicitHeight: implicitSize
}'
stub ActionButton 'Button {
    enum Treatment { Outlined, Tonal }
    property int treatment
    property bool active
    property string accessibleName
}'
stub SmallButton 'ActionButton {}'
stub DashboardIconButton 'ActionButton {
    property string iconName
    property string accessibleDescription
    property string toolTipText
}'
stub DashboardScrollArea 'ColumnLayout { property var tabSwipeTarget; property int contentSpacing }'
stub DashboardListRow 'ActionButton {
    property string title
    property string iconName
    property string status
    property color statusColor
    property int titleSize
    property int statusSize
    property int minimumRowHeight
    property Component accessory
}'

cp "$here"/tst_vpn.qml "$tmp/tests/"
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
    property bool preload
    property bool watchChanges
    property bool printErrors
    signal fileChanged()
    signal loadFailed(int error)
    signal loaded()
    function reload() {}
    function text() { return ""; }
}
QML
{
    echo 'module qs.services'
    echo 'DashboardDomain 1.0 DashboardDomain.qml'
    echo 'VpnCityDirectory 1.0 VpnCityDirectory.qml'
    for type in NordVPN VpnService Fixture Logger Profiler Config; do
        echo "singleton $type 1.0 $type.qml"
    done
} > "$tmp/qs/services/qmldir"
imports=(-import "$tmp")
if [[ -n "${QMLTEST_IMPORT:-}" ]]; then
    imports+=(-import "$QMLTEST_IMPORT")
fi
QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software "${QMLTESTRUNNER:-qmltestrunner}" \
    "${imports[@]}" -input "$tmp/tests"
