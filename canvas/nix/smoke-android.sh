#!/usr/bin/env bash
set -Eeuo pipefail
set -x
trap 'status=$?; set +e; adb logcat -d -b crash; adb logcat -d -t 1800 | grep -E "AndroidRuntime|FATAL|phenix|linker|DEBUG|libc" | tail -200; adb shell dumpsys window displays; adb shell dumpsys window windows; adb shell dumpsys input; adb shell dumpsys activity activities | tail -80; adb exec-out screencap -p > smoke-failure.png; exit "$status"' ERR
apk="${1:?APK path required}"
pkg=dev.phenix.canvas
# Android's one-time immersive-mode tutorial is a system overlay which
# can intercept input after the app starts/restarts. Acknowledge it in
# the emulator, not in production app code.
adb shell settings put secure immersive_mode_confirmations confirmed
test "$(adb shell settings get secure immersive_mode_confirmations | tr -d '\r')" = confirmed
adb install "$apk"
# Drain package-added work before launch. The previous failure was a
# package metadata-triggered activity relaunch during the first swipe.
adb shell am wait-for-broadcast-idle
adb logcat -c
launch_canvas() {
    adb shell am start -W -n "$pkg/.MainActivity"
    local focus stable=0
    # API 35 reports mCurrentFocus in the display section, not "windows".
    # InputDispatcher's FocusedWindows is an independent fallback. Require
    # actual window focus, not merely a resumed activity.
    for attempt in {1..30}; do
        focus="$(adb shell dumpsys window displays | grep -E 'mCurrentFocus=' || true)"
        if [[ -z "$focus" ]]; then
            focus="$(adb shell dumpsys input | awk '/^[[:space:]]*FocusedWindows:/{show=1;next} show && /^[[:space:]]*displayId=/{print;next} show{exit}')"
        fi
        printf 'Input focus: %s\n' "$focus"
        if grep -Eq 'dev\.phenix\.canvas/[^[:space:]}"]*MainActivity' <<< "$focus"; then
            if [[ "$focus" == "${previous_focus:-}" ]]; then stable=$((stable+1));else stable=1;fi
            previous_focus="$focus"
            if ((stable >= 5)); then
                adb shell pidof "$pkg"
                return 0
            fi
        else
            stable=0
        fi
        sleep 1
    done
    adb shell dumpsys window displays
    adb shell dumpsys input
    echo "Canvas window never received input focus" >&2
    return 1
}
# Emulator swipe is touch rather than a physical stylus. Set the
# explicit finger-drawing preference before opening the activity.
adb shell run-as "$pkg" mkdir -p shared_prefs
printf '%s' '<?xml version="1.0" encoding="utf-8"?><map><boolean name="fingerDraw" value="true"/><boolean name="dockOpen" value="false"/><string name="activeTool">phenix.ink.pen</string></map>' | adb shell -T "run-as $pkg sh -c 'cat > shared_prefs/MainActivity.xml'"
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
# A sustained sequence catches regressions in incremental scene transfer,
# repeated commits, and coalesced autosave beyond a two-stroke smoke check.
adb shell 'for n in $(seq 0 23); do y=$((160 + (n % 8) * 12)); input swipe 90 "$y" 280 "$((y + 20))" 90 || exit 1; done'
sleep 3
check_objects 26
adb shell am force-stop "$pkg"
launch_canvas
check_objects 26
if adb logcat -d -b crash | grep -q "Process: $pkg"; then
    adb logcat -d -b crash
    exit 1
fi
