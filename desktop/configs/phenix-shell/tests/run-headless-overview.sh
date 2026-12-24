#!/usr/bin/env bash
# Real layer-shell layout under a software-rendered 1920x1080 Wayland output.
set -euo pipefail

shell="$1/bin/phenix-shell"
export PHENIX_SHELL_BIN="$shell"
export XDG_RUNTIME_DIR
XDG_RUNTIME_DIR="$(mktemp -d)"
chmod 700 "$XDG_RUNTIME_DIR"
export WLR_BACKENDS=headless WLR_HEADLESS_OUTPUTS=1 WLR_LIBINPUT_NO_DEVICES=1
export WLR_RENDERER=pixman WLR_RENDERER_ALLOW_SOFTWARE=1
export QT_QPA_PLATFORM=wayland QT_QUICK_BACKEND=software
export XDG_CURRENT_DESKTOP=sway PHENIX_SHELL_TEST_MODE=1
unset WAYLAND_DISPLAY DISPLAY SWAYSOCK QS_ICON_THEME
export XDG_DATA_HOME="$XDG_RUNTIME_DIR/data" XDG_DATA_DIRS="$XDG_RUNTIME_DIR/system-data"
sway_pid=
shell_pid=
fixture_pid=
cleanup() {
    local status=$?
    if (( status != 0 )); then
        printf 'Headless shell smoke failed (exit %s)\n' "$status" >&2
        for log in sway phenix mpris; do
            if [[ -f "$XDG_RUNTIME_DIR/$log.log" ]]; then
                printf '\n--- %s.log ---\n' "$log" >&2
                tail -n 150 "$XDG_RUNTIME_DIR/$log.log" >&2
            fi
        done
    fi
    [[ -z "$fixture_pid" ]] || kill "$fixture_pid" 2>/dev/null || true
    [[ -z "$shell_pid" ]] || kill "$shell_pid" 2>/dev/null || true
    [[ -z "$sway_pid" ]] || kill "$sway_pid" 2>/dev/null || true
    rm -rf "$XDG_RUNTIME_DIR"
}
trap cleanup EXIT
cat > "$XDG_RUNTIME_DIR/sway.conf" <<'EOF'
output HEADLESS-1 mode 1920x1080 scale 1
EOF
sway -c "$XDG_RUNTIME_DIR/sway.conf" >"$XDG_RUNTIME_DIR/sway.log" 2>&1 &
sway_pid=$!
for attempt in $(seq 1 80); do
    for socket in "$XDG_RUNTIME_DIR"/wayland-*; do
        if [[ -S "$socket" ]]; then
            export WAYLAND_DISPLAY="${socket##*/}"
            break 2
        fi
    done
    sleep 0.25
done
if [[ -z "${WAYLAND_DISPLAY:-}" ]]; then
    cat "$XDG_RUNTIME_DIR/sway.log"
    exit 1
fi

"$shell" >"$XDG_RUNTIME_DIR/phenix.log" 2>&1 &
shell_pid=$!
shell_ready=false
for attempt in $(seq 1 80); do
    if timeout 3 "$shell" ipc call dashboard layout >/dev/null 2>&1; then
        shell_ready=true
        break
    fi
    if ! kill -0 "$shell_pid" 2>/dev/null; then
        cat "$XDG_RUNTIME_DIR/phenix.log"
        exit 1
    fi
    sleep 0.25
done
if [[ "$shell_ready" != true ]]; then
    printf "Timed out waiting for dashboard IPC\n" >&2
    exit 1
fi
check_layout() {
    if ! bash configs/phenix-shell/tests/check-overview-1080.sh; then
        cat "$XDG_RUNTIME_DIR/sway.log" "$XDG_RUNTIME_DIR/phenix.log"
        exit 1
    fi
}

# Exercise the packaged launcher, not a stub or a process-alive check.
launcher_target="${PHENIX_SHELL_IPC_NAMESPACE:+${PHENIX_SHELL_IPC_NAMESPACE}.}launcher"
check_launcher_calculator() {
    "$shell" ipc call "$launcher_target" open >/dev/null
    "$shell" ipc call "$launcher_target" setQuery '4+6' >/dev/null
    local raw=""
    for attempt in $(seq 1 60); do
        raw="$(timeout 3 "$shell" ipc call "$launcher_target" state visual 2>&1 || true)"
        if printf '%s\n' "$raw" | jq -e '.query == "4+6" and (.modelBusy | not) and (.resultsCount > 0) and any(.rows[]; .title | contains("10"))' >/dev/null 2>&1; then
            "$shell" ipc call "$launcher_target" close >/dev/null
            return 0
        fi
        sleep 0.25
    done
    printf 'Launcher IPC failed: %s\n' "$raw" >&2
    cat "$XDG_RUNTIME_DIR/phenix.log" >&2
    return 1
}
check_launcher_calculator
profiler_target="${PHENIX_SHELL_IPC_NAMESPACE:+${PHENIX_SHELL_IPC_NAMESPACE}.}profiler"
profiler_call() {
    "$shell" ipc call "$profiler_target" handle "$1"
}
profiler_call '{"op":"status"}' | jq -e '.mode == "off" and .recording == false'
if [[ "${PHENIX_PROFILE_TEST:-0}" == 1 ]]; then
    profiler_call '{"op":"enable"}' | jq -e '.ok == true and .mode == "spans"'
    check_launcher_calculator
    profiler_call '{"op":"collect"}' | jq -e '.ok == true and .eventCount > 0 and (.stats | length) > 0'
    profiler_call '{"op":"disable"}' | jq -e '.ok == true'
    check_launcher_calculator
else
    profiler_call '{"op":"enable"}' | jq -e '.ok == false'
fi
if grep -E "Component creation is recursing|Profiler(Store)?.*not a function" "$XDG_RUNTIME_DIR/phenix.log"; then
    cat "$XDG_RUNTIME_DIR/phenix.log" >&2
    exit 1
fi

if [[ "${PHENIX_PROFILE_TEST:-0}" == 1 ]]; then
    exit 0
fi
check_layout
python3 configs/phenix-shell/tests/notifications-fdo.py
python3 configs/phenix-shell/tests/mpris-fixture.py >"$XDG_RUNTIME_DIR/mpris.log" 2>&1 &
fixture_pid=$!
for attempt in $(seq 1 40); do
    if grep -qx ready "$XDG_RUNTIME_DIR/mpris.log"; then
        break
    fi
    if ! kill -0 "$fixture_pid" 2>/dev/null; then
        cat "$XDG_RUNTIME_DIR/mpris.log"
        exit 1
    fi
    sleep 0.25
done
export PHENIX_EXPECTED_PLAYERS=2
check_layout

media_status() {
    gdbus call --session \
        --dest org.mpris.MediaPlayer2.phenix_"$1" \
        --object-path /org/mpris/MediaPlayer2 \
        --method org.freedesktop.DBus.Properties.Get \
        org.mpris.MediaPlayer2.Player PlaybackStatus
}

target="${PHENIX_SHELL_IPC_NAMESPACE:+${PHENIX_SHELL_IPC_NAMESPACE}.}media"
if ! result="$("$shell" ipc call "$target" playPause 2>&1)" || [[ "$result" != true ]]; then
    printf 'MPRIS IPC playPause failed: %s\n' "$result" >&2
    cat "$XDG_RUNTIME_DIR/phenix.log" "$XDG_RUNTIME_DIR/mpris.log" >&2
    exit 1
fi
for attempt in $(seq 1 40); do
    if [[ "$(media_status playing)" == *Paused* ]]; then
        break
    fi
    sleep 0.1
done
playing_status="$(media_status playing)"
paused_status="$(media_status paused)"
printf 'MPRIS states after hardware-key route: %s, %s\n' "$playing_status" "$paused_status"
[[ "$playing_status" == *Paused* && "$paused_status" == *Paused* ]]

# Exercise production PopupWindow against the same real compositor, with a slow DBusMenu.
if [[ $# -ge 3 ]]; then
    kill "$shell_pid"
    wait "$shell_pid" || true
    shell_pid=
    python3 configs/phenix-shell/tests/tray-popup.py "$2/bin/quickshell" "$3"
fi
