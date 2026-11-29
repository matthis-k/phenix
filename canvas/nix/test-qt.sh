#!/usr/bin/env bash
# Run the packaged Qt executable, not the unwrapped build-tree binary.
set -euo pipefail
exe="$(realpath "${1:?Qt executable required}")"
out="$(realpath -m "${2:?artifact directory required}")"
mkdir -p "$out"
export QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software
export CANVAS_RENDER_ARTIFACT_DIR="$out"
# Keep the benchmark machine fingerprint next to the timing table.
if [[ -f nix/performance-metadata.sh ]]; then bash nix/performance-metadata.sh "$out/environment.txt"; fi
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
export HOME="$work/home"
export XDG_CACHE_HOME="$HOME/.cache"
export XDG_CONFIG_HOME="$HOME/.config"
export XDG_DATA_HOME="$HOME/.local/share"
export XDG_RUNTIME_DIR="$work/runtime"
mkdir -p "$XDG_CACHE_HOME" "$XDG_CONFIG_HOME" "$XDG_DATA_HOME" "$XDG_RUNTIME_DIR"
chmod 700 "$XDG_RUNTIME_DIR"
printf 'scenario\tstatus\texit_code\n' > "$out/results.tsv"
failed=0
run_case() {
    local name="$1" code=0
    shift
    printf '\n=== %s ===\n' "$name"
    timeout 240 "$exe" "$@" > "$out/$name.log" 2>&1 || code=$?
    cat "$out/$name.log"
    if ((code)); then
        printf '%s\tfail\t%s\n' "$name" "$code" >> "$out/results.tsv"
        failed=1
    else
        if [[ "$name" == benchmark ]]; then touch "$out/benchmark-complete"; fi
        printf '%s\tpass\t0\n' "$name" >> "$out/results.tsv"
    fi
}
run_case renderer --smoke-test
run_case shell --shell-test
QT_SCALE_FACTOR=2 run_case icons-hidpi --icon-test
for kind in mouse keyboard pen touch trackpad mixed media parity capture; do
    run_case "$kind" --input-scenario "$kind"
done
run_case benchmark --benchmark
cat "$out/results.tsv"
if [[ -n "${GITHUB_STEP_SUMMARY:-}" ]]; then
    {
        echo '### Qt device scenarios'
        echo '| Scenario | Status | Exit code |'
        echo '|---|---|---|'
        tail -n +2 "$out/results.tsv" | while IFS=$'\t' read -r name status code; do
            printf '| %s | %s | %s |\n' "$name" "$status" "$code"
        done
        if [[ -f "$out/performance.tsv" ]]; then
            echo; echo '### CPU performance (milliseconds)'; echo '```'; cat "$out/performance.tsv"; echo '```'
        fi
    } >> "$GITHUB_STEP_SUMMARY"
fi
exit "$failed"
