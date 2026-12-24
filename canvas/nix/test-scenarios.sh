#!/usr/bin/env bash
# Play every scenario file, each in a fresh application and home directory.
set -euo pipefail
exe="$(realpath "${1:?verification build of phenix-canvas required}")"
scenarios="$(realpath "${2:?scenario directory required}")"
out="$(realpath -m "${3:?artifact directory required}")"
mkdir -p "$out"
export QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
count=0
failed=0
for file in "$scenarios"/*.json; do
    [[ -e "$file" ]] || continue
    count=$((count + 1))
    name="$(basename "$file" .json)"
    mkdir -p "$work/$name/runtime"
    chmod 700 "$work/$name/runtime"
    HOME="$work/$name" XDG_RUNTIME_DIR="$work/$name/runtime" \
        timeout 240 "$exe" --scenario "$file" --artifacts "$out/$name" 2>&1 | tee "$out/$name.log" || failed=1
done
if ((count == 0)); then echo "No scenarios in $scenarios" >&2; exit 1; fi
exit "$failed"
