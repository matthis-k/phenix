#!/usr/bin/env bash
set -euo pipefail
{
    printf 'schema=canvas-perf-v1\ncommit=%s\n' "${GITHUB_SHA:-$(git rev-parse HEAD)}"
    printf 'runner=%s\narch=%s\n' "${RUNNER_OS:-local}" "$(uname -m)"
    printf 'cpu=%s\n' "$(grep -m1 '^model name' /proc/cpuinfo 2>/dev/null | cut -d: -f2- | xargs || true)"
    printf 'suite=%s\n' "${CANVAS_BENCH_SUITE:-default}"
    uname -sr
    # Minimal containers can have a working renderer without a mounted
    # CPU topology. Keep the revision and other metadata in that case.
    if command -v lscpu >/dev/null && topology=$(lscpu 2>/dev/null); then
        printf '%s\n' "$topology"
    else
        printf 'cpu_topology=unavailable\n'
    fi
    if command -v rustc >/dev/null; then rustc -Vv; fi
    printf 'utc=%s\n' "$(date -u +%FT%TZ)"
} > "${1:?metadata output path}"
