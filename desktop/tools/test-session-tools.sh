#!/usr/bin/env bash
# Test the entry scripts with deterministic logind/UWSM responses.
set -euo pipefail

tools="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
export PATH="$tmp:$PATH" PHENIX_FIXTURE="$tmp"
unset XDG_SESSION_ID

cat > "$tmp/loginctl" <<'STUB'
#!/usr/bin/env bash
case "$*" in
    "show-session auto --property=Id --value") echo 42 ;;
    "lock-session 42") touch "$PHENIX_FIXTURE/requested" ;;
    "show-session 42 --property=LockedHint --value")
        test -f "$PHENIX_FIXTURE/requested" || exit 4
        echo "${PHENIX_LOCK_HINT:-no}"
        ;;
    *) exit 4 ;;
esac
STUB
cat > "$tmp/uwsm" <<'STUB'
#!/usr/bin/env bash
if [[ "$*" == "check is-active" ]]; then
    [[ "${PHENIX_UWSM_ACTIVE:-0}" == 1 ]]
elif [[ "$1 $2" == "app --" ]]; then
    shift 2
    printf '%s\n' wrapped
    exec "$@"
else
    exit 4
fi
STUB
cat > "$tmp/sleep" <<'STUB'
#!/usr/bin/env bash
exit 0
STUB
chmod +x "$tmp/"{loginctl,uwsm,sleep}

PHENIX_LOCK_HINT=yes bash "$tools/lock-session.sh"
if PHENIX_LOCK_HINT=no bash "$tools/lock-session.sh" 2>"$tmp/error"; then
    echo "Missing locker must not report success" >&2
    exit 1
fi
grep -q 'did not confirm locking' "$tmp/error"
[[ "$(bash "$tools/graphical-launch.sh" printf '%s' 'two words')" == 'two words' ]]
[[ "$(PHENIX_UWSM_ACTIVE=1 bash "$tools/graphical-launch.sh" printf '%s' 'two words')" == $'wrapped\ntwo words' ]]
echo "Session tools: logind confirmation, missing locker, and UWSM/standalone argv passed"

# Verify the smoke entry point's logic without claiming this fixture is a
# compositor, a portal UI, or an authentication test.
cat > "$tmp/loginctl" <<'STUB'
#!/usr/bin/env bash
case "$*" in
    "show-session auto --property=Id --value") echo 42 ;;
    "show-session 42 --property=Type --value") echo wayland ;;
    "show-session 42 --property=LockedHint --value") echo no ;;
    *) exit 4 ;;
esac
STUB
cat > "$tmp/systemctl" <<'STUB'
#!/usr/bin/env bash
case "$*" in
    "--user is-active --quiet graphical-session.target"|"--user is-active --quiet xdg-desktop-autostart.target") exit 0 ;;
    "--user show-environment")
        printf 'WAYLAND_DISPLAY=%s\nXDG_CURRENT_DESKTOP=%s\n' "${PHENIX_FIXTURE_DISPLAY:-wayland-7}" "$XDG_CURRENT_DESKTOP" ;;
    *) exit 4 ;;
esac
STUB
cat > "$tmp/busctl" <<'STUB'
#!/usr/bin/env bash
case "$*" in
    *"org.freedesktop.portal.FileChooser version") echo 'u 4' ;;
    *"org.freedesktop.portal.ScreenCast version")
        [[ "${PHENIX_FIXTURE_PORTAL:-1}" == 1 ]] || exit 4
        echo 'u 5' ;;
    *"GetNameOwner s org.freedesktop.impl.portal.desktop.gtk"|*"GetNameOwner s org.freedesktop.impl.portal.desktop.hyprland") echo 's ":1.16"' ;;
    *) exit 4 ;;
esac
STUB
cat > "$tmp/phenix-lock-session" <<'STUB'
#!/usr/bin/env bash
touch "$PHENIX_FIXTURE/locked-explicitly"
STUB
chmod +x "$tmp/"{systemctl,busctl,phenix-lock-session}
export XDG_CURRENT_DESKTOP="Hyprland:Phenix" WAYLAND_DISPLAY=wayland-7 XDG_RUNTIME_DIR="$tmp" PHENIX_UWSM_ACTIVE=1
printf '42\n' > "$tmp/autostart"
bash -euo pipefail "$tools/desktop-session-smoke.sh" --expect-autostart "$tmp/autostart" >"$tmp/output"
grep -q 'The autostart probe ran in this login' "$tmp/output"
test ! -e "$tmp/locked-explicitly"
bash -euo pipefail "$tools/desktop-session-smoke.sh" --lock >"$tmp/output"
test -e "$tmp/locked-explicitly"
grep -q 'session reported locked and then unlocked' "$tmp/output"

if PHENIX_FIXTURE_DISPLAY=wayland-8 bash -euo pipefail "$tools/desktop-session-smoke.sh" 2>"$tmp/error"; then
    echo "Stale systemd user environment must fail" >&2
    exit 1
fi
grep -q 'different Wayland display' "$tmp/error"
if PHENIX_FIXTURE_PORTAL=0 bash -euo pipefail "$tools/desktop-session-smoke.sh" 2>"$tmp/error"; then
    echo "Missing portal backend must fail" >&2
    exit 1
fi
grep -q 'ScreenCast could not report its version' "$tmp/error"
printf '41\n' > "$tmp/autostart"
if bash -euo pipefail "$tools/desktop-session-smoke.sh" --expect-autostart "$tmp/autostart" 2>"$tmp/error"; then
    echo "A stale autostart marker must fail" >&2
    exit 1
fi
grep -q 'autostart probe belongs to an older or different login' "$tmp/error"
echo "Session smoke: current/missing portal, stale environment, stale autostart, and opt-in lock passed"
