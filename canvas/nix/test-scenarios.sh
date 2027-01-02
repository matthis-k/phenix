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
printf 'scenario\tstatus\texit_code\n' > "$out/results.tsv"
for file in "$scenarios"/*.json; do
    [[ -e "$file" ]] || continue
    count=$((count + 1))
    name="$(basename "$file" .json)"
    mkdir -p "$work/$name/runtime" "$out/$name"
    chmod 700 "$work/$name/runtime"
    rm -f "$out/$name/scenario.exit"
    status=0
    printf '\n=== %s ===\n' "$name"
    HOME="$work/$name" XDG_RUNTIME_DIR="$work/$name/runtime" \
        timeout 240 "$exe" --scenario "$file" --artifacts "$out/$name" 2>&1 | tee "$out/$name.log" || status=$?
    # Both direct executables and device launchers report the shared result.
    # No result (crash, timeout, wrong build) can be treated as a passing case.
    result=pass
    if [[ ! -f "$out/$name/scenario.exit" || "$(cat "$out/$name/scenario.exit")" != "$status" ]]; then
        echo "Missing or inconsistent scenario outcome: $name (launcher exit $status)" >&2
        result=fail
    elif (( status != 0 )); then
        result=fail
    fi
    if [[ "$result" == fail ]]; then failed=1; fi
    printf '%s\t%s\t%s\n' "$name" "$result" "$status" >> "$out/results.tsv"
done
if ((count == 0)); then echo "No scenarios in $scenarios" >&2; exit 1; fi
cat "$out/results.tsv"
exit "$failed"
