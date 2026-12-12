#!/usr/bin/env bash
# Production NordVPN and VPN service QML with an in-process CLI boundary.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
services=$(cd "$here/../.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp"/{Quickshell/Io,qs/services,tests}
cp "$services"/{NordVPN,VpnService}.qml "$tmp/qs/services/"
cp "$here"/{Process,StdioCollector}.qml "$tmp/Quickshell/Io/"
cp "$here"/Fixture.qml "$tmp/qs/services/"
cp "$services/../launcher/tests/wifi-connect/stubs/"{Logger,Profiler,Config}.qml "$tmp/qs/services/"
sed -i 's/primaryAccent:/good: "#a6e3a1", warning: "#f9e2af", primaryAccent:/' "$tmp/qs/services/Config.qml"
# Render the real VPN section against minimal stand-ins for unrelated shell UI.
mkdir -p "$tmp/ui" "$tmp/qs/components" "$tmp/qs/animations"
cp "$services/../modules/quickmenu/network/VpnSection.qml" "$tmp/ui/"
cat > "$tmp/qs/components/qmldir" <<'QML'
module qs.components
Icon 1.0 Icon.qml
SmallButton 1.0 SmallButton.qml
InfoRow 1.0 InfoRow.qml
QML
printf 'import QtQuick\nItem {property string iconName; property color color; property int implicitSize}\n' > "$tmp/qs/components/Icon.qml"
printf 'import QtQuick.Controls.Basic\nButton {}\n' > "$tmp/qs/components/SmallButton.qml"
printf 'import QtQuick\nItem {property string label; property string value}\n' > "$tmp/qs/components/InfoRow.qml"
printf 'module qs.animations\n' > "$tmp/qs/animations/qmldir"
printf 'import QtQuick\nItem {property real downloadRate; property real uploadRate; property color accentColor}\n' > "$tmp/ui/NetworkMetricsRow.qml"
cat > "$tmp/ui/VpnDestinationList.qml" <<'QML'
import QtQuick
Item {
    property var tabSwipeTarget
    property int itemSpacing
    property int rowHeight
    property int itemIconSize
    property int itemTextSize
    property int itemSubtextSize
    property int iconTextGap
    property int horizontalPadding
    property int verticalPadding
}
QML
printf 'pragma Singleton\nimport QtQml\nQtObject {property real vpnRxBytesPerSecond: 0; property real vpnTxBytesPerSecond: 0}\n' > "$tmp/qs/services/Stats.qml"
sed -i 's/readonly property var styling:/readonly property var spacing: ({xs:4})\n    readonly property var colors: ({mauve:"#cba6f7"})\n    readonly property var styling:/; s/text1:/text0: "#ffffff", text2: "#dddddd", bg3: "#45475a", text1:/' "$tmp/qs/services/Config.qml"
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
QML
{ echo 'module qs.services'; for type in NordVPN VpnService Fixture Logger Profiler Config Stats; do
    echo "singleton $type 1.0 $type.qml"
done; } > "$tmp/qs/services/qmldir"
QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software "${QMLTESTRUNNER:-qmltestrunner}" \
    -import "$tmp" -input "$tmp/tests"
