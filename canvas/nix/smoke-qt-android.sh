#!/usr/bin/env bash
set -Eeuo pipefail
pkg=dev.phenix.canvas.qtpreview
trap 'adb logcat -d -b crash; adb logcat -d -t 1000 | tail -200; adb exec-out screencap -p > qt-android-failure.png' ERR
adb install "${1:?APK path required}"
adb shell am wait-for-broadcast-idle
adb logcat -c
adb shell monkey -p "$pkg" -c android.intent.category.LAUNCHER 1
for attempt in {1..30}; do
    if adb shell pidof "$pkg" >/dev/null && adb shell dumpsys window displays | grep -q "mCurrentFocus=.*$pkg"; then
        break
    fi
    sleep 1
done
adb shell pidof "$pkg"
adb shell dumpsys window displays | grep "mCurrentFocus=.*$pkg"
sleep 3
adb exec-out screencap -p > qt-android-start.png
# Verify the actual Rust application opened and persisted a notebook rather
# than merely showing an Android/Qt splash screen.
file="$(adb shell run-as "$pkg" find files -name default.canvas | tr -d '\r' | head -1)"
test -n "$file"
tmp="$(mktemp)"
adb exec-out run-as "$pkg" cat "$file" > "$tmp"
python3 - "$tmp" <<'PY'
import sqlite3, json, sys
with sqlite3.connect(sys.argv[1]) as db:
    row = db.execute("SELECT payload FROM document WHERE id=1").fetchone()
    assert isinstance(json.loads(row[0])["objects"], list)
PY
rm -f "$tmp"
if adb logcat -d -b crash | grep -Fq "Process: $pkg"; then
    exit 1
fi
