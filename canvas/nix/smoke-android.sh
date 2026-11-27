#!/usr/bin/env bash
set -euo pipefail
apk="${1:?APK path required}"
pkg=dev.phenix.canvas
adb install "$apk"
adb logcat -c
adb shell am start -W -n "$pkg/.MainActivity"
sleep 2
adb shell pidof "$pkg"
# A swipe well inside the canvas produces a real plugin-backed pen gesture.
adb shell input swipe 120 160 280 280 500
sleep 2
# Confirm persisted notebook exists and is not empty (debuggable build).
adb shell run-as "$pkg" test -s files/notebook.canvas
adb shell am force-stop "$pkg"
adb shell am start -W -n "$pkg/.MainActivity"
sleep 1
adb shell pidof "$pkg"
if adb logcat -d -b crash | grep -q "Process: $pkg"; then
    adb logcat -d -b crash
    exit 1
fi
