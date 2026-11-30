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
mode_filter="${3:-both}"
group="${4:-all}"
case "$mode_filter" in cpu|gpu) modes=("$mode_filter");; both) modes=(cpu gpu);; *) exit 2;; esac
case "$group" in all) expected=10;; scale|workload) expected=4;; mixed) expected=2;; *) exit 2;; esac
export CANVAS_BENCH_GROUP="$group"
for mode in "${modes[@]}"; do
    # Isolated CI shards avoid accumulating work and allocator high-water
    # marks across unrelated workloads; retain full local runs when requested.
    rc=0
    xvfb-run -a -s '-screen 0 1280x800x24' timeout "${CANVAS_BENCH_TIMEOUT:-900}" "$exe" --large-canvas-bench "$mode" > "$out/$mode.log" 2>&1 || rc=$?
    cat "$out/$mode.log"
    complete="$(grep -c "^large canvas fixture complete: $mode " "$out/$mode.log" || true)"
    if [[ "$rc" != 0 || "$complete" != "$expected" ]]; then
        echo "Incomplete benchmark: $mode/$group exit=$rc completed=$complete expected=$expected" >&2
        status=1
    fi
done
for file in "$out"/large-canvas-*-summary.tsv; do
    [[ -f "$file" ]] || continue
    cat "$file"
done
# Surface the worst observed frames with their work deltas directly in
# the CI log; the complete per-frame table is retained in the artifact.
for mode in "${modes[@]}"; do
    file="$out/large-canvas-$mode-frame-work.tsv"
    if [[ ! -s "$file" ]] || ! awk 'END {exit NR<2}' "$file"; then
        echo "Missing frame work attribution: $mode/$group" >&2
        status=1
        continue
    fi
    echo "Slowest frames: $mode/$group (work attribution)"
    head -n 1 "$file"
    tail -n +2 "$file" | LC_ALL=C sort -t 
    {
        echo '### Large canvas benchmarks (observational; Mesa software OpenGL)'
        echo "Shard: $mode_filter/$group. Exit status: $status. Raw samples, summaries, images and environment are retained as artifacts."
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
\t' -k11,11gr | awk 'NR<=12'
done
if [[ -n "${GITHUB_STEP_SUMMARY:-}" ]]; then
    {
        echo '### Large canvas benchmarks (observational; Mesa software OpenGL)'
        echo "Shard: $mode_filter/$group. Exit status: $status. Raw samples, summaries, images and environment are retained as artifacts."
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
