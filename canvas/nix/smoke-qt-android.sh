#!/usr/bin/env bash
set -Eeuo pipefail
set -x
pkg=dev.phenix.canvas.qtpreview
trap 'adb logcat -d -b crash; adb logcat -d -t 1000 | tail -200; adb exec-out screencap -p > qt-android-failure.png' ERR
adb shell settings put secure immersive_mode_confirmations confirmed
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
# Query accessible geometry instead of assuming the desktop/phone layout.
adb shell uiautomator dump /sdcard/canvas-ui.xml
adb pull /sdcard/canvas-ui.xml /tmp/canvas-ui.xml
read -r fx fy x1 y1 x2 y2 < <(python3 - <<'PY'
import xml.etree.ElementTree as ET,re
nodes=list(ET.parse("/tmp/canvas-ui.xml").iter("node"))
def bounds(name):
    for n in nodes:
        if n.get("content-desc")==name or n.get("text")==name:
            b=list(map(int,re.findall(r"\d+",n.get("bounds",""))))
            if len(b)==4 and b[2]>b[0] and b[3]>b[1]: return b
    raise SystemExit("Missing accessible "+name)
a,b,c,d=bounds("Finger drawing")
l,t,r,bt=bounds("Drawing surface")
print((a+c)//2,(b+d)//2,l+(r-l)//4,t+(bt-t)//4,l+(r-l)*3//4,t+(bt-t)//2)
PY
)
check_strokes() {
    adb exec-out run-as "$pkg" cat "$file" > "$tmp"
    python3 - "$tmp" "$1" <<'PY'
import sqlite3,json,sys
with sqlite3.connect(sys.argv[1]) as db:
    objects=json.loads(db.execute("SELECT payload FROM document WHERE id=1").fetchone()[0])["objects"]
    strokes=[o for o in objects if o["type_id"]=="phenix.ink.stroke"]
    assert len(strokes)==int(sys.argv[2]),objects
PY
}
check_strokes 0
adb shell input swipe "$x1" "$y1" "$x2" "$y2" 400
sleep 1
check_strokes 0
adb shell input tap "$fx" "$fy"
adb shell uiautomator dump /sdcard/canvas-ui.xml
adb pull /sdcard/canvas-ui.xml /tmp/canvas-ui.xml
python3 - <<'PY'
import xml.etree.ElementTree as ET
nodes=list(ET.parse("/tmp/canvas-ui.xml").iter("node"))
toggles=[n.attrib for n in nodes if n.get("content-desc")=="Finger drawing" or n.get("text")=="Finger drawing"]
assert any(n.get("checked")=="true" for n in toggles), ("Finger ink toggle did not activate", toggles)
PY
adb shell input swipe "$x1" "$y1" "$x2" "$y2" 400
sleep 2
check_strokes 1
adb exec-out screencap -p > qt-android-finger-ink.png
adb shell am force-stop "$pkg"
adb shell monkey -p "$pkg" -c android.intent.category.LAUNCHER 1
sleep 4
check_strokes 1
adb exec-out screencap -p > qt-android-reopened.png
rm -f "$tmp"
if adb logcat -d -b crash | grep -Fq "Process: $pkg"; then
    exit 1
fi
