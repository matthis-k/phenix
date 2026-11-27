#!/usr/bin/env bash
set -Eeuo pipefail
set -x
trap 'status=$?; set +e; adb logcat -d -b crash; adb logcat -d -t 1800 | grep -E "AndroidRuntime|FATAL|phenix|linker|DEBUG|libc" | tail -200; adb shell dumpsys activity activities | tail -80; exit "$status"' ERR
apk="${1:?APK path required}"
pkg=dev.phenix.canvas
adb install "$apk"
adb logcat -c
adb shell am start -W -n "$pkg/.MainActivity"
sleep 2
adb shell pidof "$pkg" || { adb logcat -d -b all | tail -500; false; }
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
    assert len(objects) >= int(sys.argv[2]), objects
    assert any(o["type_id"] == "phenix.ink.stroke" for o in objects)
PY
}
check_objects 1
adb shell am force-stop "$pkg"
adb shell am start -W -n "$pkg/.MainActivity"
sleep 1
adb shell pidof "$pkg"
adb shell input swipe 140 200 240 320 400
sleep 2
check_objects 2
if adb logcat -d -b crash | grep -q "Process: $pkg"; then
    adb logcat -d -b crash
    exit 1
fi
