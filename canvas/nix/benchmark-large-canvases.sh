#!/usr/bin/env bash
set -euo pipefail
exe="$(realpath "${1:?Qt executable required}")"
out="$(realpath -m "${2:?artifact directory required}")"
mkdir -p "$out"
export CANVAS_RENDER_ARTIFACT_DIR="$out"
export LIBGL_ALWAYS_SOFTWARE=1 QT_QPA_PLATFORM=xcb QSG_RHI_BACKEND=opengl QSG_RENDER_LOOP=basic
unset QT_QUICK_BACKEND
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
export XDG_CONFIG_HOME="$work/config" XDG_DATA_HOME="$work/data" XDG_CACHE_HOME="$work/cache" XDG_RUNTIME_DIR="$work/runtime"
mkdir -p "$XDG_CONFIG_HOME" "$XDG_DATA_HOME" "$XDG_CACHE_HOME" "$XDG_RUNTIME_DIR"
chmod 700 "$XDG_RUNTIME_DIR"
# Stable fixed seed plus a deterministic rotating seed for this revision.
if [[ -z "${CANVAS_BENCH_SEED:-}" ]]; then
    revision="${GITHUB_SHA:-$(git rev-parse HEAD)}"
    export CANVAS_BENCH_SEED="$((16#${revision:0:12}))"
fi
printf 'rotating_seed=%s\n' "$CANVAS_BENCH_SEED" > "$out/seed.txt"
CANVAS_BENCH_SUITE=large-canvases bash nix/performance-metadata.sh "$out/environment.txt"
status=0
for mode in cpu gpu; do
    xvfb-run -a -s '-screen 0 1280x800x24' timeout 420 "$exe" --large-canvas-bench "$mode" > "$out/$mode.log" 2>&1 || status=1
    cat "$out/$mode.log"
done
for file in "$out"/large-canvas-*-summary.tsv; do
    [[ -f "$file" ]] || continue
    cat "$file"
done
if [[ -n "${GITHUB_STEP_SUMMARY:-}" ]]; then
    {
        echo '### Large canvas benchmarks (observational; Mesa software OpenGL)'
        echo 'Raw samples, full per-stage summaries, screenshots, seed and environment are in contact-render-performance/large-canvases.'
        echo 'Same local content, changing remote object count; no performance thresholds.'
        echo '| Backend | Fixture | Local | Remote | Stage | Median ms | P95 ms |'
        echo '|---|---|---:|---:|---|---:|---:|'
        for file in "$out"/large-canvas-*-summary.tsv; do
            [[ -f "$file" ]] || continue
            awk -F '\t' 'NR>1 && ($9=="small_pan_frame_readback" || $9=="small_pan_navigation" || $9=="phenix.ink.pencil_preview" || $9=="open_and_prepare") {printf "| %s | %s | %s | %s | %s | %s | %s |\n",$1,$2,$4,$5,$9,$11,$12}' "$file"
        done
    } >> "$GITHUB_STEP_SUMMARY"
fi
exit "$status"
