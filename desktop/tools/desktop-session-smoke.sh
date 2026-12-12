# The packaged entry point supplies this helper's GNU/systemd/UWSM dependencies.
usage() {
    cat <<'HELP'
Usage: phenix-desktop-session-smoke [--expect-autostart FILE] [--lock]

Verify the running Hyprland/UWSM user session, portal routing, and autostart target.
--expect-autostart FILE also verifies a probe containing the current logind session ID.
--lock actively locks the session. Use only after verifying your unlock method.
HELP
}

fail() {
    printf 'FAIL: %s\n' "$*" >&2
    exit 1
}

check_lock=0
autostart_file=
while [[ $# -gt 0 ]]; do
    case "$1" in
        --help|-h) usage; exit 0 ;;
        --expect-autostart)
            [[ $# -ge 2 && -n "$2" ]] || fail '--expect-autostart needs a file name.'
            autostart_file="$2"
            shift ;;
        --lock) check_lock=1 ;;
        *) fail "Unknown option: $1" ;;
    esac
    shift
done

[[ ":${XDG_CURRENT_DESKTOP:-}:" == *:Hyprland:* ]] || fail 'Run inside a Hyprland Wayland session.'
[[ -n "${WAYLAND_DISPLAY:-}" && -n "${XDG_RUNTIME_DIR:-}" ]] || fail 'Wayland display or runtime directory is missing.'
session="$(loginctl show-session "${XDG_SESSION_ID:-auto}" --property=Id --value)" || fail 'logind session lookup failed.'
[[ -n "$session" ]] || fail 'No logind session ID.'
[[ "$(loginctl show-session "$session" --property=Type --value)" == wayland ]] || fail 'logind does not report a Wayland session.'
uwsm check is-active || fail 'UWSM is not managing this session.'
systemctl --user is-active --quiet graphical-session.target || fail 'graphical-session.target is inactive.'
systemctl --user is-active --quiet xdg-desktop-autostart.target || fail 'xdg-desktop-autostart.target is inactive.'
manager_env="$(systemctl --user show-environment)" || fail 'Cannot read the systemd user activation environment.'
grep -Fxq -- "WAYLAND_DISPLAY=$WAYLAND_DISPLAY" <<< "$manager_env" || fail 'systemd user manager has a different Wayland display.'
grep -Fxq -- "XDG_CURRENT_DESKTOP=$XDG_CURRENT_DESKTOP" <<< "$manager_env" || fail 'systemd user manager has a different desktop identity.'
printf '%s\n' 'PASS: logind, UWSM, graphical-session target, and imported Wayland environment.'

portal=org.freedesktop.portal.Desktop
portal_path=/org/freedesktop/portal/desktop
for interface in FileChooser ScreenCast; do
    if ! version="$(busctl --user --timeout=10s get-property "$portal" "$portal_path" "org.freedesktop.portal.$interface" version)" ||
        [[ ! "$version" =~ ^u[[:space:]][1-9][0-9]*$ ]]; then
        fail "Portal interface $interface could not report its version."
    fi
    printf 'PASS: %s portal version %s.\n' "$interface" "${version#u }"
done

# GetNameOwner deliberately does not activate a backend itself: these owners
# must already be present after asking the front-end to use its interfaces.
for backend in gtk hyprland; do
    name="org.freedesktop.impl.portal.desktop.$backend"
    busctl --user --timeout=10s call org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus GetNameOwner s "$name" >/dev/null ||
        fail "$name is not claimed after making portal requests."
done
printf '%s\n' 'PASS: GTK and Hyprland own their portal names; chooser/screencast UI still needs a client test.'

if [[ -n "$autostart_file" ]]; then
    [[ -r "$autostart_file" ]] || fail 'The autostart probe did not create its file.'
    [[ "$(cat -- "$autostart_file")" == "$session" ]] || fail 'The autostart probe belongs to an older or different login.'
    printf '%s\n' 'PASS: The autostart probe ran in this login.'
else
    printf '%s\n' 'PASS: The desktop autostart target is active (not a per-entry check).'
fi

if (( check_lock )); then
    printf '%s\n' 'Locking now. Unlock normally to finish this check.'
    phenix-lock-session || fail 'The Phenix lock request did not reach LockedHint=yes.'
    for ((attempt=0; attempt<120; attempt++)); do
        if [[ "$(loginctl show-session "$session" --property=LockedHint --value)" == no ]]; then
            printf '%s\n' 'PASS: The session reported locked and then unlocked.'
            exit 0
        fi
        sleep 1
    done
    fail 'The session did not report unlocked within two minutes.'
fi
