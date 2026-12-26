#!/usr/bin/env bash
# Evaluate the production backend/ranking/presentation model without launching actions.
set -euo pipefail
tests=$(cd "$(dirname "$0")" && pwd)
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
python3 "$tests/intent-audit/stage.py" "$(dirname "$tests")" "$scratch"
QML_XHR_ALLOW_FILE_READ=1 QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software "${QMLTESTRUNNER:-qmltestrunner}" \
    -import "$scratch/imports" -input "$scratch/imports/qs/plugins/launcher/tests" "$@"
