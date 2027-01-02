#!/usr/bin/env bash
# Fast, compositor-free reusable behavior tests. Works with Qt in a Nix
# dev shell or with any Qt 6.8+ qmltestrunner on PATH.
set -euo pipefail
module_dir="${PHENIX_QTLIB_ROOT:-$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)}"
export QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software
runner="${QMLTESTRUNNER:-qmltestrunner}"
qml_path=()
if [[ -n "${PHENIX_QML_IMPORT_PATH:-}" ]]; then
    qml_path=(-import "$PHENIX_QML_IMPORT_PATH")
fi
for name in ColorSelection ChoiceGroup ActionAffordance ConfirmationStress DisclosureClip EdgeDragHandle FilteredChoiceLifecycle FocusInk LocalControlPalette MarqueeMotion MotionPalette NarrowMenus PopupPalette SharedControls SharedMenus SurfaceLayers ThemeBinding; do
    "$runner" "${qml_path[@]}" -import "$module_dir" -input "$module_dir/tests/tst_$name.qml"
done
