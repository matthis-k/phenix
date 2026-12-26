#!/usr/bin/env bash
# Run the production Wi-Fi backend, query model and routing with service doubles,
# without a compositor or real NetworkManager calls. Qt 6.8+ QtTest required.
set -euo pipefail
tests=$(cd "$(dirname "$0")" && pwd)
launcher=$(dirname "$tests")
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
mkdir -p "$scratch/utils" "$scratch"/{logic,policies,backends/actions,backends/tree,providers,network,tests,imports/Quickshell,imports/qs/services}
cp "$launcher"/logic/*.{qml,js} "$scratch/logic/"
# Quickshell's directory loader imports singleton files by filename. In
# stock Qt resolve the same types with qmldir while leaving their code intact.
for component in "$scratch"/logic/*.qml; do
    if grep -q '^pragma Singleton' "$component"; then
        type=$(basename "$component" .qml)
        printf 'singleton %s 1.0 %s.qml\n' "$type" "$type" >> "$scratch/logic/qmldir"
    fi
    sed -i '/^import "[^"]*\.qml"$/d' "$component"
    # Qt 6.8 reserves bare "final"; the shell's pinned Qt accepts its
    # existing trace helper. Rename that test copy's helper, not its logic.
    sed -i -e 's/DecisionTrace\.final(/DecisionTrace.recordFinal(/g' -e 's/\bfunction final(/function recordFinal(/g' -e 's/^[ ]*final(/        recordFinal(/g' "$component"
done
cp "$launcher/PolicyRegistry.qml" "$scratch/"
printf 'singleton PolicyRegistry 1.0 PolicyRegistry.qml\n' > "$scratch/qmldir"
cp "$launcher"/policies/*.qml "$scratch/policies/"
cp "$launcher"/backends/{CalculatorBackend,LauncherBackendBase,WifiConnectBackend,TreeBackendBase}.qml "$scratch/backends/"
cp "$launcher"/providers/{Arithmetic.js,CalculatorProvider.qml} "$scratch/providers/"
cp "$launcher"/backends/tree/*.qml "$scratch/backends/tree/"
cp "$launcher"/backends/actions/NetworkActions.qml "$scratch/backends/actions/"
cp "$launcher/../dashboard/network/NetworkInteractionState.qml" "$scratch/network/"
cp "$tests"/wifi-connect/tst_wifi_connect.qml "$scratch/tests/"
cp "$tests"/tst_calculator_preview.qml "$scratch/tests/"
cp "$tests"/wifi-connect/stubs/QuickshellSingleton.qml "$scratch/imports/Quickshell/Singleton.qml"
printf 'module Quickshell\nSingleton 1.0 Singleton.qml\n' > "$scratch/imports/Quickshell/qmldir"
for name in Logger Profiler TestMode NetworkService Config; do
    cp "$tests/wifi-connect/stubs/$name.qml" "$scratch/imports/qs/services/"
done
printf 'module qs.services\n%s\n' "" > "$scratch/imports/qs/services/qmldir"
for name in Logger Profiler TestMode NetworkService Config; do
    printf 'singleton %s 1.0 %s.qml\n' "$name" "$name" >> "$scratch/imports/qs/services/qmldir"
done
QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software "${QMLTESTRUNNER:-qmltestrunner}" \
    -import "$scratch/imports" -input "$scratch/tests"
