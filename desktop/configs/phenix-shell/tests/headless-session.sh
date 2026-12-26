# shellcheck shell=bash
# Sourced: a private runtime directory and a software-rendered 1920x1080 sway
# in it. The caller's exit trap calls end_session.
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
end_session() {
    [[ -z "$sway_pid" ]] || kill "$sway_pid" 2>/dev/null || true
    rm -rf "$XDG_RUNTIME_DIR"
}
start_session() {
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
}
