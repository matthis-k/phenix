#!/usr/bin/env bash
# Compare the newest completed reference artifact on this branch. The raw
# benchmark result always remains available even when a reference is absent.
set -euo pipefail
artifact="${1:?artifact name}"
out="${2:?output directory}"
file="${3:?timing filename}"
if [[ ! -s "$out/$file" || ! -s "$out/environment.txt" ]]; then exit 0; fi
if [[ -z "${GH_TOKEN:-}" || -z "${GITHUB_REPOSITORY:-}" ]]; then exit 0; fi
branch="${GITHUB_HEAD_REF:-${GITHUB_REF_NAME:-}}"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
# The workflow may have failed for unrelated jobs; the benchmark's own
# completion marker is what matters. Query the same branch, newest first.
runs="$(gh api --method GET "repos/$GITHUB_REPOSITORY/actions/workflows/canvas-product.yml/runs" -f branch="$branch" -f status=completed -F per_page=20 --jq '.workflow_runs[].id' 2>/dev/null || true)"
for run in $runs; do
    [[ "$run" == "${GITHUB_RUN_ID:-}" ]] && continue
    rm -rf "$tmp/reference"; mkdir -p "$tmp/reference"
    if ! gh run download "$run" --repo "$GITHUB_REPOSITORY" --name "$artifact" --dir "$tmp/reference" >/dev/null 2>&1; then continue; fi
    [[ -s "$tmp/reference/$file" && -s "$tmp/reference/environment.txt" && -f "$tmp/reference/benchmark-complete" ]] || continue
    python3 nix/compare-performance.py "$tmp/reference/$file" "$out/$file" "$tmp/reference/environment.txt" "$out/environment.txt" "$run" > "$out/comparison.md"
    cat "$out/comparison.md"
    if [[ -n "${GITHUB_STEP_SUMMARY:-}" ]]; then cat "$out/comparison.md" >> "$GITHUB_STEP_SUMMARY"; fi
    exit 0
done
printf '### Performance comparison\nNo complete earlier benchmark reference found for this branch.\n' > "$out/comparison.md"
if [[ -n "${GITHUB_STEP_SUMMARY:-}" ]]; then cat "$out/comparison.md" >> "$GITHUB_STEP_SUMMARY"; fi
