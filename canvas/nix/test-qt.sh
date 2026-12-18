#!/usr/bin/env bash
# Run the packaged Qt executable, not the unwrapped build-tree binary.
set -euo pipefail
exe="$(realpath "${1:?Qt executable required}")"
out="$(realpath -m "${2:?artifact directory required}")"
manifest="${3:-apps/qt/executable-checks.tsv}"
mkdir -p "$out"
export QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software
rm -f "$out/benchmark-complete"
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
    local name="$1" artifact_dir="$2" code=0
    shift 2
    local -a environment=()
    if [[ "${1:-}" == *=* ]]; then environment+=("$1"); shift; fi
    printf '\n=== %s ===\n' "$name"
    local state="$work/$name"
    mkdir -p "$state/home" "$state/config" "$state/data" "$state/cache" "$artifact_dir"
    HOME="$state/home" CANVAS_RENDER_ARTIFACT_DIR="$artifact_dir" XDG_CONFIG_HOME="$state/config" XDG_DATA_HOME="$state/data" \
        XDG_CACHE_HOME="$state/cache" env "${environment[@]}" timeout 240 "$exe" "$@" > "$out/$name.log" 2>&1 || code=$?
    cat "$out/$name.log"
    if ((code)); then
        printf '%s\tfail\t%s\n' "$name" "$code" >> "$out/results.tsv"
        failed=1
    else
        if [[ "$name" == benchmark ]]; then touch "$out/benchmark-complete"; fi
        printf '%s\tpass\t0\n' "$name" >> "$out/results.tsv"
    fi
}
# Run the provider failure cases on the same Qt runtime as the verifier.
provider="$(dirname "$exe")/../libexec/phenix-canvas-tests/canvas-notebook-provider-test"
if [[ ! -x "$provider" ]]; then provider="$(dirname "$exe")/canvas-notebook-provider-test"; fi
provider_status=0
"$provider" > "$out/canvas-notebook-provider.log" 2>&1 || provider_status=$?
cat "$out/canvas-notebook-provider.log"
if (( provider_status )); then failed=1; provider_result=fail; else provider_result=pass; fi
printf 'canvas-notebook-provider\t%s\t%s\n' "$provider_result" "$provider_status" >> "$out/results.tsv"
# CTest and the installed-app gate consume the same app-level cases.
check_count=0
while IFS='|' read -r name override arguments; do
    [[ "$name" == canvas-* ]] || continue
    check_count=$((check_count + 1))
    artifact_dir="$out/$name"
    if [[ "$name" == canvas-input-diagnostic-native ]]; then artifact_dir="$out/canvas-input-diagnostic"; fi
    if [[ "$name" == canvas-input-diagnostic ]]; then rm -f "$artifact_dir/qt-diagnostic.json"; fi
    read -r -a args <<< "$arguments"
    for i in "${!args[@]}"; do args[i]="${args[i]/@ARTIFACTS@/$artifact_dir}"; done
    if [[ "$override" == - ]]; then
        run_case "$name" "$artifact_dir" "${args[@]}"
    else
        run_case "$name" "$artifact_dir" "$override" "${args[@]}"
    fi
done < "$manifest"
if ((check_count == 0)); then echo 'No executable Qt checks were configured' >&2; exit 1; fi
# Performance reporting stays in the installed-app benchmark path.
run_case benchmark "$out" --benchmark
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
