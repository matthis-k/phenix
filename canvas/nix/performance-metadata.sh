#!/usr/bin/env bash
set -euo pipefail
{
    printf 'schema=canvas-perf-v1\ncommit=%s\n' "${GITHUB_SHA:-$(git rev-parse HEAD)}"
    printf 'runner=%s\narch=%s\n' "${RUNNER_OS:-local}" "$(uname -m)"
    uname -sr
    if command -v lscpu >/dev/null; then lscpu; fi
    if command -v rustc >/dev/null; then rustc -Vv; fi
    printf 'utc=%s\n' "$(date -u +%FT%TZ)"
} > "${1:?metadata output path}"
