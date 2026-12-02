#!/usr/bin/env bash
set -Eeuo pipefail
set -x
pkg=dev.phenix.canvas.qtpreview
trap 'adb logcat -d -b crash; adb logcat -d -t 1000 | tail -200; adb exec-out screencap -p > qt-android-failure.png' ERR
# Tablet-only target: 1920x1200 physical pixels at 240dpi, i.e.
# the same 1280x800 logical viewport. The phone AVD capped the previous
# 2560-pixel override at 1920; keep both dimensions within that limit.
adb shell wm size 1200x1920
adb shell wm density 240
# Use WindowManager's rotation commands rather than just writing settings.
# Ignore app orientation requests for this landscape-only test fixture.
lock_landscape() {
    adb shell settings put system accelerometer_rotation 0
    adb shell wm fixed-to-user-rotation enabled
    adb shell wm user-rotation lock 1
}
lock_landscape
# Android can reset its orientation on activity recreation. Verify the
# actual physical framebuffer before using landscape touch coordinates.
wait_landscape_frame() {
    local path="$1" attempt
    for attempt in {1..15}; do
        adb exec-out screencap -p > "$path"
        if python3 -c 'import struct,sys; f=open(sys.argv[1],"rb"); h=f.read(24); sys.exit(0 if len(h)==24 and struct.unpack(">II",h[16:24])==(1920,1200) else 1)' "$path"; then
            return 0
        fi
        lock_landscape
        sleep 1
    done
    echo "Expected 1920x1200 landscape framebuffer: $path"
    return 1
}
adb shell settings put secure immersive_mode_confirmations confirmed
adb install "${1:?APK path required}"
# Verify the first-launch default independently of persisted preferences.
adb shell pm clear "$pkg"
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
# Activity focus is not application readiness: Android can focus the Qt
# window while native initialization is still running behind its splash.
# Require a saved Rust notebook and an accessible drawing surface.
wait_for_canvas() {
    local attempt candidate
    for attempt in {1..30}; do
        candidate="$(adb shell run-as "$pkg" find files -name default.canvas 2>/dev/null | tr -d '\r' | head -1 || true)"
        if [[ -n "$candidate" ]] &&
            adb shell uiautomator dump /sdcard/canvas-ready.xml >/dev/null 2>&1 &&
            adb shell cat /sdcard/canvas-ready.xml | grep -q 'content-desc="Drawing surface"'; then
            file="$candidate"
            return 0
        fi
        sleep 2
    done
    echo "Qt application did not expose a notebook and drawing surface"
    adb shell dumpsys window displays | grep -E 'mCurrentFocus|mFocusedApp' || true
    return 1
}
wait_for_canvas
adb logcat -d | grep -F "Canvas contact renderer: GPU"
# The emulator may reset the rotation policy while Android boots.
lock_landscape
# Give the scenegraph a completed presentation after accessibility is ready.
sleep 2
# Wait for the real rotated framebuffer, not merely an active window.
wait_landscape_frame qt-android-start.png
adb shell wm user-rotation
adb shell wm size
python3 - <<'PY'
import struct
with open("qt-android-start.png","rb") as f:
    header=f.read(24)
assert header[:8]==b"\x89PNG\r\n\x1a\n"
w,h=struct.unpack(">II",header[16:24])
assert (w,h)==(1920,1200), ("Expected landscape tablet framebuffer",w,h)
print("Tablet verification framebuffer:",w,h)
PY
adb shell wm size
adb shell wm density
# Check the visual integrity of the empty paper away from dock and system bars.
# Keep collecting the interaction artifacts even if the pixel check fails.
visual_status=0
/usr/bin/python3 - <<'PY' || visual_status=$?
from PIL import Image
im=Image.open("qt-android-start.png").convert("RGB")
w,h=im.size
paper=(250,249,244)
wrong=[]
for x in (.35,.50,.65,.80,.90):
    for y in (.25,.40,.55,.70):
        p=im.getpixel((int(w*x),int(h*y)))
        if max(abs(a-b) for a,b in zip(p,paper))>3:
            wrong.append((x,y,p))
assert not wrong, ("Canvas paper is not uniformly rendered",wrong)
print("Android blank-paper pixel check: PASS")
PY
# Verify the actual Rust application opened and persisted a notebook rather
# than merely showing an Android/Qt splash screen.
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
geometry="$(python3 - <<'PY'
import xml.etree.ElementTree as ET,re
nodes=list(ET.parse("/tmp/canvas-ui.xml").iter("node"))
def bounds(name):
    for n in nodes:
        if n.get("content-desc")==name or n.get("text")==name:
            b=list(map(int,re.findall(r"\d+",n.get("bounds",""))))
            if len(b)==4 and b[2]>b[0] and b[3]>b[1]: return b
    raise SystemExit("Missing accessible "+name)
# The emulator uses 240 dpi (1.5 physical pixels/logical pixel).
# Undo/redo must remain fully reachable above the Android taskbar.
for name in ("Undo","Redo"):
    x,y,r,b=bounds(name)
    assert b<=1200-96, ("Dock action clipped by system bars",name,(x,y,r,b))
    # Accessibility reports integer physical edges; allow one pixel of
    # rounding. Desktop separately asserts the actual 48dp item size.
    assert b-y>=71 and r-x>=71, ("Dock touch target too small",name,(x,y,r,b))
a,b,c,d=bounds("Finger drawing")
l,t,r,bt=bounds("Drawing surface")
print((a+c)//2,(b+d)//2,l+(r-l)//4,t+(bt-t)//4,l+(r-l)*3//4,t+(bt-t)//2)
PY
)"
read -r fx fy x1 y1 x2 y2 <<< "$geometry"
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
wait_for_canvas
sleep 2
check_strokes 1
lock_landscape
wait_landscape_frame qt-android-reopened.png
# Capture the actual Android settings panel through native accessibility
# and touch events, not the desktop shell or a synthesized image.
tap_accessible() {
    adb shell uiautomator dump /sdcard/canvas-ui.xml >/dev/null
    adb pull /sdcard/canvas-ui.xml /tmp/canvas-ui.xml >/dev/null
    local xy
    xy="$(python3 - "$1" <<'PY'
import sys,re,xml.etree.ElementTree as ET
for node in ET.parse("/tmp/canvas-ui.xml").iter("node"):
    if sys.argv[1] in (node.get("content-desc"),node.get("text")):
        b=list(map(int,re.findall(r"\d+",node.get("bounds",""))))
        if len(b)==4 and b[2]>b[0] and b[3]>b[1]:
            print((b[0]+b[2])//2,(b[1]+b[3])//2)
            break
else:
    raise SystemExit("Missing accessible control: "+sys.argv[1])
PY
)"
    adb shell input tap $xy
    sleep 1
}
# The root starts closed. Discover the brush family and open the
# family with a swipe, then invoke the active item with a hold.
swipe_accessible_inward() {
    adb shell uiautomator dump /sdcard/canvas-ui.xml >/dev/null
    adb pull /sdcard/canvas-ui.xml /tmp/canvas-ui.xml >/dev/null
    local xy
    xy="$(python3 - "$1" <<'PY'
import sys,re,xml.etree.ElementTree as ET
for node in ET.parse("/tmp/canvas-ui.xml").iter("node"):
    if sys.argv[1] in (node.get("content-desc"),node.get("text")):
        b=list(map(int,re.findall(r"\d+",node.get("bounds",""))))
        if len(b)==4 and b[2]>b[0] and b[3]>b[1]:
            print((b[0]+b[2])//2,(b[1]+b[3])//2)
            break
else:
    raise SystemExit("Missing accessible swipe origin: "+sys.argv[1])
PY
)"
    local x y
    read -r x y <<< "$xy"
    if [[ "${2:-swipe}" == hold ]]; then
        adb shell input swipe "$x" "$y" "$x" "$y" 1000
    else
        adb shell input swipe "$x" "$y" "$((x+110))" "$y" 300
    fi
    sleep 1
}
swipe_accessible_inward "Brushes"
adb exec-out screencap -p > qt-android-tablet-brush-family.png
swipe_accessible_inward "Ink pen" hold
adb exec-out screencap -p > qt-android-tablet-gesture-settings.png
tap_accessible "Expand tool settings"
adb exec-out screencap -p > qt-android-tablet-full-settings.png
tap_accessible "Collapse to quick settings"
adb exec-out screencap -p > qt-android-tablet-compact-settings.png
# Exercise the default accelerated path without enabling a hidden setting.
adb logcat -d | grep -F "Canvas contact renderer: GPU"
tap_accessible "All tools"
# The library opens in the current ink category. Graphite has its own
# accessible tile, independent of whether it is pinned in the dock.
tap_accessible "Graphite"
wait_landscape_frame qt-android-gpu-before.png
adb shell input swipe "$x1" "$((y2+140))" "$x2" "$((y2+140))" 600
sleep 2
check_strokes 2
adb logcat -d | grep -F "Graphite stroke path: GPU contact shader — automatic accumulation"
# Backend selection alone cannot prove that the shader actually linked.
# Keep the pixel assertion below and fail explicitly on pipeline errors.
if adb logcat -d | grep -E 'Failed to link shader program|Failed to build graphics pipeline state|Vertex output name .* does not match fragment input' > qt-contact-shader-errors.log; then
    cat qt-contact-shader-errors.log
    exit 1
fi
adb exec-out screencap -p > qt-android-gpu-graphite.png
/usr/bin/python3 - "$x1" "$x2" "$((y2+140))" <<'PY'
import sys
from PIL import Image
a,b=[Image.open(p).convert("RGB") for p in ("qt-android-gpu-before.png","qt-android-gpu-graphite.png")]
x1,x2,y=map(int,sys.argv[1:])
assert a.size==b.size==(1920,1200), ("Unexpected graphite framebuffer dimensions",a.size,b.size)
assert 0<=x1<x2<a.width and 0<=y-12<=y+12<a.height, ("Graphite test coordinates outside framebuffer",x1,x2,y)
changed=sum(sum(b.getpixel((x,j)))<sum(a.getpixel((x,j)))-12 for x in range(x1+24,x2-24) for j in range(y-12,y+13))
assert changed>30, ("No visible graphite pigment from GPU path",changed)
PY
adb exec-out run-as "$pkg" cat "$file" > "$tmp"
python3 - "$tmp" <<'PY'
import sqlite3,json,sys
with sqlite3.connect(sys.argv[1]) as db:
    objects=json.loads(db.execute("SELECT payload FROM document WHERE id=1").fetchone()[0])["objects"]
    assert objects[-1]["payload"]["texture"] is not None, "Expected a persisted graphite stroke"
PY
adb exec-out screencap -p > qt-android-gpu-graphite.png
# Diagnostic comparison only, not a replacement for the accelerated smoke.
activity="$(adb shell cmd package resolve-activity --brief "$pkg" | tr -d '\r' | tail -1)"
adb shell am force-stop "$pkg"
if adb shell am start -n "$activity" --es applicationArguments "--software-scenegraph"; then
    if wait_for_canvas; then
        sleep 2
        adb exec-out screencap -p > qt-android-software-diagnostic.png
        adb logcat -d | grep -F "Canvas diagnostic: software scenegraph requested" || echo "Software backend request not confirmed"
    else
        adb exec-out screencap -p > qt-android-software-not-ready.png
        echo "::warning::Software diagnostic did not initialize a drawing surface; no valid comparison"
    fi
fi
rm -f "$tmp"
if adb logcat -d -b crash | grep -Fq "Process: $pkg"; then
    exit 1
fi
exit "$visual_status"
