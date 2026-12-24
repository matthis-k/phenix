#!/usr/bin/env bash
# The real keyring service asks the real dialog, and a virtual keyboard answers.
# Usage: test.sh OO7_DAEMON OUTPUT_DIR, inside a D-Bus session
# whose service directories include the prompt package.
set -euo pipefail

daemon=$1 out=$2
export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman
export QT_QPA_PLATFORM=wayland QT_QUICK_BACKEND=software
mkdir -p "$out"

fail() {
  grim "$out/failure.png" || true
  echo "FAIL: $*" >&2
  tail -n 40 "$out"/*.log >&2
  exit 1
}

wait_for() {
  local what=$1
  shift
  for _ in $(seq 150); do
    "$@" >/dev/null 2>&1 && return
    sleep 0.1
  done
  fail "$what"
}

echo 'output HEADLESS-1 resolution 800x600' >"$out/sway.conf"
sway -c "$out/sway.conf" >"$out/sway.log" 2>&1 &
wait_for "compositor" compgen -G "$XDG_RUNTIME_DIR/wayland-*.lock"
WAYLAND_DISPLAY=$(basename "$XDG_RUNTIME_DIR"/wayland-*.lock .lock)
export WAYLAND_DISPLAY
SWAYSOCK=$(compgen -G "$XDG_RUNTIME_DIR/sway-ipc.*.sock")
export SWAYSOCK
dbus-update-activation-environment WAYLAND_DISPLAY QT_QPA_PLATFORM QT_QUICK_BACKEND FONTCONFIG_FILE

start_daemon() {
  XDG_CURRENT_DESKTOP=KDE "$daemon" --verbose >>"$out/daemon.log" 2>&1 &
  daemon_pid=$!
  wait_for "keyring service" busctl --user status org.freedesktop.secrets
}

stop_daemon() {
  kill "$daemon_pid"
  wait "$daemon_pid" || true
}

title() { swaymsg -t get_tree | jq -r '.. | objects | select(.app_id? == "dev.phenix.SecretPrompt") | .name'; }
shows() { [[ $(title) == "$1" ]]; }
# Typing before the field has the focus would lose the first keys.
focused() { swaymsg -t get_tree | jq -e '.. | objects | select(.app_id? == "dev.phenix.SecretPrompt") | .focused' && sleep 0.5; }

store() { printf secret-value | timeout 30 oo7-cli store "$1" "name=$1" >"$out/$1.log" 2>&1 & client=$!; }
# Each call plugs in a new keyboard. Keys sent before Qt attaches to it are lost.
keys() { wtype -s 300 "$@"; }
unlock() { timeout 30 phenix-keyring-unlock >"$out/unlock.log" 2>&1 & client=$!; }
secret() { timeout 10 oo7-cli lookup "name=$1" --secret-only; }

start_daemon

echo "== an unused keyring does not ask at login"
timeout 10 phenix-keyring-unlock || fail "nothing to unlock"

echo "== a new keyring asks for its password twice"
store first
wait_for "create dialog" shows "Create keyring"
wait_for "create dialog focus" focused
grim "$out/create.png"
keys correct -k Return
sleep 0.3
keys wrong -k Return
sleep 0.5
shows "Create keyring" || fail "a mismatch must keep the dialog open"
grim "$out/mismatch.png"
keys -k BackSpace -k BackSpace -k BackSpace -k BackSpace -k BackSpace correct -k Return
wait "$client" || fail "store after creating the keyring"
grep -q "from fd, length 7" "$out/daemon.log" || fail "the password arrived changed"

echo "== a locked keyring rejects a wrong password, then opens"
stop_daemon
start_daemon
unlock
wait_for "unlock dialog" shows "Unlock keyring"
wait_for "unlock dialog focus" focused
keys wrong -k Return
sleep 2
shows "Unlock keyring" || fail "a wrong password must keep the dialog open"
grim "$out/wrong.png"
keys correct -k Return
wait "$client" || fail "unlock"
[[ $(secret first) == secret-value ]] || fail "wrong secret returned"

echo "== cancelling refuses the request"
stop_daemon
start_daemon
unlock
wait_for "unlock dialog" shows "Unlock keyring"
wait_for "unlock dialog focus" focused
keys -k Escape
wait "$client" || fail "cancelling at login must not count as a failure"
wait_for "dialog to close" shows ""
[[ -z $(secret first) ]] || fail "a cancelled prompt must not open the keyring"

echo "== a dialog closes when the service goes away"
unlock
wait_for "unlock dialog" shows "Unlock keyring"
stop_daemon
wait_for "dialog to close" shows ""

echo "== nobody else can ask"
start_daemon
if busctl --user call org.kde.secretprompter /SecretPrompter org.kde.secretprompter \
  UnlockCollectionPrompt osss /fake "" "" Login 2>"$out/refused.log"; then
  fail "a stranger could open the password dialog"
fi
grep -qi "access denied" "$out/refused.log" || fail "refused for another reason"

grep -qw "wrong\|correct" "$out/daemon.log" && fail "a password was logged"
echo "secret prompt: passed"
