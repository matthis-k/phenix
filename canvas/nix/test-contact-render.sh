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
CANVAS_BENCH_SUITE=contact-render bash nix/performance-metadata.sh "$out/environment.txt"
xvfb-run -a -s '-screen 0 1280x800x24' glxinfo -B > "$out/graphics.txt"
cat "$out/graphics.txt"
status=0
for mode in probe accumulation cpu gpu; do
    args=(--contact-scene-bench "$mode")
    if [[ "$mode" == probe ]]; then args=(--graphite-gpu-probe); fi
    if [[ "$mode" == accumulation ]]; then args=(--contact-accumulation-probe); fi
    xvfb-run -a -s '-screen 0 1280x800x24' timeout 240 "$exe" "${args[@]}" > "$out/$mode.log" 2>&1 || status=1
    cat "$out/$mode.log"
done
# Compare actual CPU/GPU fixtures from the two independent native runs.
xvfb-run -a -s '-screen 0 1280x800x24' timeout 60 "$exe" --compare-contact-scenes "$out" > "$out/parity.log" 2>&1 || status=1
cat "$out/parity.log"
if [[ -f "$out/contact-backend-parity.tsv" ]]; then cat "$out/contact-backend-parity.tsv"; fi
# Retain timing rows in ordinary logs as well as artifacts and summaries.
for file in "$out"/contact-*-performance.tsv; do
    [[ -f "$file" ]] || continue
    cat "$file"
done
if [[ -n "${GITHUB_STEP_SUMMARY:-}" ]]; then
    {
        echo '### Swept-contact scene benchmarks (Mesa software OpenGL)'
        echo 'Frame readback includes synchronous rendering and pixel transfer; not hardware GPU timing.'
        if [[ -f "$out/contact-backend-parity.tsv" ]]; then
            echo 'CPU/GPU active-region parity (provisional gates):'
            echo '```'; cat "$out/contact-backend-parity.tsv"; echo '```'
        fi
        for file in "$out"/contact-*-performance.tsv; do
            [[ -f "$file" ]] || continue
            echo '```'; cat "$file"; echo '```'
        done
    } >> "$GITHUB_STEP_SUMMARY"
fi
exit "$status"
