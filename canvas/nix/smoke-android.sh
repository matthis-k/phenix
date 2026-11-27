#!/usr/bin/env bash
set -Eeuo pipefail
set -x
trap 'status=$?; set +e; adb logcat -d -b crash; adb logcat -d -t 1800 | grep -E "AndroidRuntime|FATAL|phenix|linker|DEBUG|libc" | tail -200; adb shell dumpsys window windows; adb shell dumpsys activity activities | tail -80; adb exec-out screencap -p > smoke-failure.png; exit "$status"' ERR
apk="${1:?APK path required}"
pkg=dev.phenix.canvas
# Android's one-time immersive-mode tutorial is a system overlay which
# can intercept input after the app starts/restarts. Acknowledge it in
# the emulator, not in production app code.
adb shell settings put secure immersive_mode_confirmations confirmed
test "$(adb shell settings get secure immersive_mode_confirmations | tr -d '\r')" = confirmed
adb install "$apk"
adb logcat -c
launch_canvas() {
    adb shell am start -W -n "$pkg/.MainActivity"
    local windows
    for attempt in {1..20}; do
        windows="$(adb shell dumpsys window windows)"
        if grep -E 'mCurrentFocus=.*dev\.phenix\.canvas/.*MainActivity' <<< "$windows"; then
            adb shell pidof "$pkg"
            # Allow the immersive inset transition to finish.
            sleep 2
            return 0
        fi
        sleep 1
    done
    printf '%s\n' "$windows"
    echo "Canvas window never received input focus" >&2
    return 1
}
# Emulator swipe is touch rather than a physical stylus. Set the
# explicit finger-drawing preference before opening the activity.
adb shell run-as "$pkg" mkdir -p shared_prefs
printf '%s' '<?xml version="1.0" encoding="utf-8"?><map><boolean name="fingerDraw" value="true"/><boolean name="dockOpen" value="false"/></map>' | adb shell -T "run-as $pkg sh -c 'cat > shared_prefs/MainActivity.xml'"
launch_canvas
# A swipe well inside the canvas produces a real plugin-backed pen gesture.
adb shell input swipe 120 160 280 280 500
sleep 2
# Confirm persisted notebook exists and is not empty (debuggable build).
tmp="$(mktemp)"
trap 'rm -f "$tmp"' EXIT
check_objects() {
    adb exec-out run-as "$pkg" cat files/notebook.canvas > "$tmp"
    python3 - "$tmp" "$1" <<'PY'
import json, sqlite3, sys
with sqlite3.connect(sys.argv[1]) as db:
    row = db.execute("SELECT payload FROM document WHERE id=1").fetchone()
    objects = json.loads(row[0])["objects"]
    strokes = [o for o in objects if o["type_id"] == "phenix.ink.stroke"]
    assert len(strokes) == int(sys.argv[2]), objects
    assert len({o["id"] for o in strokes}) == len(strokes), "duplicate stroke IDs"
PY
}
check_objects 1
adb shell am force-stop "$pkg"
launch_canvas
# Verify persistence before drawing the second independent stroke.
check_objects 1
adb shell input swipe 140 200 240 320 400
sleep 2
check_objects 2
if adb logcat -d -b crash | grep -q "Process: $pkg"; then
    adb logcat -d -b crash
    exit 1
fi
