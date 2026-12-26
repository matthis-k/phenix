#!/usr/bin/env bash
# Start shells built from different plugin lists and check that each loads
# exactly its list and works without the plugins it lacks.
# Arguments: pairs of a shell package and its plugin IDs, separated by commas.
set -euo pipefail

# shellcheck source=headless-session.sh
source "$(dirname "$0")/headless-session.sh"
shell_pid=
log="$XDG_RUNTIME_DIR/phenix.log"
cleanup() {
    local status=$?
    if (( status != 0 )); then
        printf 'Failed with the plugins: %s\n' "${ids:-none}" >&2
        cat "$log" >&2 || true
    fi
    [[ -z "$shell_pid" ]] || kill "$shell_pid" 2>/dev/null || true
    end_session
}
trap cleanup EXIT
start_session

while (( $# )); do
    shell="$1/bin/phenix-shell" ids="$2"
    shift 2
    "$shell" >"$log" 2>&1 &
    shell_pid=$!
    call() { timeout 5 "$shell" ipc call "$@"; }
    listed() { [[ ",$ids," == *",$1,"* ]]; }

    loaded=
    for attempt in $(seq 1 80); do
        kill -0 "$shell_pid"
        loaded="$(call shell plugins 2>/dev/null)" && break
        sleep 0.25
    done
    [[ "$(jq -r 'join(",")' <<<"$loaded")" == "$ids" ]]

    if listed radial; then
        call radial openAt 900 500
        call radial close
    fi
    if listed launcher; then
        call launcher open
        call launcher setQuery wifi >/dev/null
        for attempt in $(seq 1 40); do
            state="$(call launcher state visual)"
            jq -e '.query == "wifi" and (.modelBusy | not)' <<<"$state" >/dev/null && break
            sleep 0.25
        done
        # The entries that open a dashboard page need the dashboard.
        call query pipeline "bluetooth settings" >"$XDG_RUNTIME_DIR/pipeline"
        if listed bluetooth && listed dashboard; then
            grep -q desktop-actions:dashboard "$XDG_RUNTIME_DIR/pipeline"
        else
            ! grep -q desktop-actions:dashboard "$XDG_RUNTIME_DIR/pipeline" || exit 1
        fi
        call query pipeline "vpn settings" >"$XDG_RUNTIME_DIR/pipeline"
        if listed vpn && listed network && listed dashboard; then
            grep -q desktop-actions:vpn-picker "$XDG_RUNTIME_DIR/pipeline"
        else
            ! grep -q desktop-actions:vpn-picker "$XDG_RUNTIME_DIR/pipeline" || exit 1
        fi
        call query pipeline "wifi settings" >"$XDG_RUNTIME_DIR/pipeline"
        if listed network && listed dashboard; then
            grep -q wifi-connect:settings "$XDG_RUNTIME_DIR/pipeline"
        else
            ! grep -q wifi-connect:settings "$XDG_RUNTIME_DIR/pipeline" || exit 1
        fi
        call launcher close
    fi
    if listed dashboard; then
        # Each feature brings its page. Without it, the overview opens.
        for page in network:wifi bluetooth audio notifications power:energy stats; do
            tab="${page#*:}"
            call dashboard open "$tab"
            listed "${page%:*}" || tab=overview
            call dashboard layout | jq -e --arg tab "$tab" \
                '.[0] | .activeTab == $tab and (.panel.pages | any(.tab == $tab and .loaded))' >/dev/null
        done
        call dashboard close
    fi
    if listed sample; then
        [[ "$(call sample greet)" == "hello from HEADLESS-1" ]]
    fi

    if grep -E "TypeError|ReferenceError" "$log"; then
        exit 1
    fi
    kill "$shell_pid"
    wait "$shell_pid" || true
    shell_pid=
    printf 'ok: %s\n' "${ids:-no plugins}"
done
