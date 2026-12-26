#!/usr/bin/env bash
# The plugin rules that need a build: the kernel names no plugin, and Canvas
# runs without plugins and with one from outside.
set -euo pipefail
src="${1:?Canvas source required}"
empty="${2:?application without plugins required}"
stamp="${3:?application with the triangle stamp required}"
out="${4:?artifact directory required}"
mkdir -p "$out"
export QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
export HOME="$work" XDG_RUNTIME_DIR="$work/runtime"
mkdir -m 700 "$XDG_RUNTIME_DIR"

# Tests may name the tools they use, so leave out test files and test modules.
ids="$(cd "$src/plugins" && printf '%s\n' */ | tr -d / | paste -sd '|')"
kernel() {
    find "$src/apps/qt" -maxdepth 1 -type f \( -name '*.qml' -o -name '*.js' -o -name '*.h' -o -name '*.cpp' -o -name '*.cmake' -o -name CMakeLists.txt \) \
        ! -name '*verification*' ! -name '*_test.cpp'
    find "$src"/crates/{canvas-app,canvas-core,canvas-input,canvas-render}/src -name '*.rs' ! -name '*test*' ! -name '*scenarios.rs'
}
if kernel | while read -r file; do
    awk -v file="${file#"$src"/}" 'test && /mod .*\{/ { exit } { test = /#\[cfg\(test\)\]/; print file ":" FNR ": " $0 }' "$file"
done | grep -E "phenix\.($ids)\.|plugins/($ids)\b|\.rs:.*canvas_($ids)::"; then
    echo "The kernel names a plugin" >&2
    exit 1
fi

# No plugin to test it with, so the shipped mode runs until the time is up.
code=0
timeout 8 "$empty" > "$out/empty.log" 2>&1 || code=$?
cat "$out/empty.log"
[[ "$code" == 124 ]] || { echo "Canvas without plugins stopped with $code" >&2; exit 1; }
if grep -E 'qrc:/.*(Error|not |Cannot|Unable)' "$out/empty.log"; then exit 1; fi

"$stamp" --scenario "$src/apps/demo/examples/triangle-stamp/scenario.json" --artifacts "$out/stamp" 2>&1 | tee "$out/stamp.log"
# None of our drawing tools came along.
if grep -a -q 'phenix\.ink\.pen' "$(dirname "$stamp")/.phenix-canvas-wrapped"; then
    echo "An unlisted plugin was built" >&2
    exit 1
fi
