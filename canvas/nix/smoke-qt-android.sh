#!/usr/bin/env bash
set -Eeuo pipefail
set -x
apk="${1:?APK path required}"
python3 nix/android-package-manifest.py verify "$apk" "$(dirname "$apk")/package.json" \
    "${GITHUB_SHA:-$(git rev-parse HEAD)}" x86_64
pkg=dev.phenix.canvas
if [[ -n "${CANVAS_ANDROID_EXPECT_PAGE_SIZE:-}" ]]; then
    actual_page_size="$(adb shell getconf PAGE_SIZE | tr -d '\r')"
    if [[ "$actual_page_size" != "$CANVAS_ANDROID_EXPECT_PAGE_SIZE" ]]; then
        echo "Expected Android page size $CANVAS_ANDROID_EXPECT_PAGE_SIZE; got $actual_page_size" >&2
        exit 1
    fi
fi
capture_failure() {
    local status=$?
    # Qt uses the "default" Android log tag for native messages. Retain the
    # startup logs even when the process has already exited, including QML
    # loader failures that precede an Android activity teardown.
    adb logcat -d -b crash || true
    adb logcat -d -b all -v threadtime > qt-android-failure.log || true
    grep -Ei " (default|Qt[^ :]*|qml)[[:space:]]*:|QML:|QML root missing|FATAL EXCEPTION|FORTIFY|Fatal signal" qt-android-failure.log | tail -200 || true
    adb exec-out screencap -p > qt-android-failure.png || true
    return "$status"
}
trap capture_failure ERR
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
adb install "$apk"
# Verify the first-launch default independently of persisted preferences.
adb shell cmd uimode night no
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
# Require a saved Rust notebook and an accessible drawing surface. Qt may
# append the page navigation hint to the name after adding a second page.
wait_for_canvas() {
    local attempt candidate
    for attempt in {1..30}; do
        candidate="$(adb shell run-as "$pkg" find files -name notebook.canvas 2>/dev/null | tr -d '\r' | head -1 || true)"
        if [[ -n "$candidate" ]] &&
            adb shell uiautomator dump /sdcard/canvas-ready.xml >/dev/null 2>&1 &&
            adb shell cat /sdcard/canvas-ready.xml | grep -F -e '.canvasSurface"' -e 'content-desc="Drawing surface' >/dev/null; then
            file="$candidate"
            return 0
        fi
        sleep 2
    done
    echo "Qt application did not expose a notebook and drawing surface"
    adb exec-out cat /sdcard/canvas-ready.xml | tr '>' '\n' | grep -E 'canvasSurface|Drawing surface' || true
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
paper=(239,241,245)  # Catppuccin Latte paper on the explicitly light emulator.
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
import sqlite3, sys
with sqlite3.connect(sys.argv[1]) as db:
    assert db.execute("SELECT count(*) FROM page").fetchone() == (1,)
PY
# Query accessible geometry instead of assuming the desktop/phone layout.
adb shell uiautomator dump /sdcard/canvas-ui.xml
adb pull /sdcard/canvas-ui.xml /tmp/canvas-ui.xml
adb shell dumpsys window displays > /tmp/canvas-android-display.txt
geometry="$(python3 nix/android-dock-targets.py /tmp/canvas-ui.xml /tmp/canvas-android-display.txt)"
read -r fx fy x1 y1 x2 y2 <<< "$geometry"
check_strokes() {
    adb exec-out run-as "$pkg" cat "$file" > "$tmp"
    python3 - "$tmp" "$1" <<'PY'
import sqlite3,sys
with sqlite3.connect(sys.argv[1]) as db:
    strokes=db.execute("SELECT count(*) FROM object WHERE page=1 AND type='phenix.ink.stroke'").fetchone()[0]
    assert strokes==int(sys.argv[2]), ("persisted ink strokes", strokes, "expected", sys.argv[2])
PY
}
check_strokes 0
adb shell input swipe "$x1" "$y1" "$x2" "$y2" 400
sleep 1
check_strokes 0
# A new user can opt into ink from the first-use hint. The original
# sidebar control must then switch it off and back on independently.
read -r hint_x hint_y < <(python3 - <<'PY'
import re
import xml.etree.ElementTree as ET
nodes = list(ET.parse("/tmp/canvas-ui.xml").iter("node"))
def button(name):
    return next(n for n in nodes if n.get("resource-id", "").endswith("." + name))
x, y, right, bottom = map(int, re.findall(r"-?\d+", button("startFingerDrawing").get("bounds")))
assert right-x >= 71 and bottom-y >= 71 and button("dismissDrawingTip").get("enabled") == "true"
print((x+right)//2, (y+bottom)//2)
PY
)
adb shell input tap "$hint_x" "$hint_y"
adb shell uiautomator dump /sdcard/canvas-ui.xml
adb pull /sdcard/canvas-ui.xml /tmp/canvas-ui.xml
python3 - <<'PY'
import xml.etree.ElementTree as ET
nodes = list(ET.parse("/tmp/canvas-ui.xml").iter("node"))
assert any(n.get("resource-id", "").endswith(".fingerDrawButton") and n.get("checked")=="true" for n in nodes)
assert not any(n.get("resource-id", "").endswith(".startFingerDrawing") for n in nodes)
PY
adb shell input tap "$fx" "$fy"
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
# Capture the actual Android settings panel through native accessibility
# and touch events, not the desktop shell or a synthesized image.
refresh_accessibility() {
    adb shell uiautomator dump /sdcard/canvas-ui.xml >/dev/null
    adb pull /sdcard/canvas-ui.xml /tmp/canvas-ui.xml >/dev/null
}
accessible_center() {
    refresh_accessibility
    python3 - "$1" <<'PY'
import re
import sys
import xml.etree.ElementTree as ET
for node in ET.parse("/tmp/canvas-ui.xml").iter("node"):
    # Qt includes the QML object name at the end of the Android resource ID.
    # Named controls remain identifiable when TalkBack appends their description.
    if node.get("enabled") == "true" and (sys.argv[1] in (node.get("content-desc"), node.get("text"))
            or node.get("resource-id", "").endswith("." + sys.argv[1])):
        bounds = list(map(int, re.findall(r"-?\d+", node.get("bounds", ""))))
        if len(bounds) == 4:
            x, y, right, bottom = bounds
            if right > x and bottom > y:
                print((x + right) // 2, (y + bottom) // 2)
                break
else:
    raise SystemExit("Missing accessible control: " + sys.argv[1])
PY
}
tap_accessible() {
    local x y
    read -r x y < <(accessible_center "$1")
    adb shell input tap "$x" "$y"
    sleep 1
}
# Undo and redo belong to this editor session. Check both via real taps,
# then force a cold start and verify the redone stroke is still on disk.
tap_accessible "Undo"
check_strokes 0
tap_accessible "Redo"
check_strokes 1
adb shell am force-stop "$pkg"
adb shell monkey -p "$pkg" -c android.intent.category.LAUNCHER 1
wait_for_canvas
check_strokes 1
refresh_accessibility
if grep -q '\.startFingerDrawing"' /tmp/canvas-ui.xml; then
    echo "First-use hint returned after a cold start"
    exit 1
fi
lock_landscape
wait_landscape_frame qt-android-reopened.png
# Tap the family to open the picker, then hold the pen to open settings.
tap_accessible "dockTool-phenix.ink.pen"
adb exec-out screencap -p > qt-android-tablet-brush-family.png
read -r pen_x pen_y < <(accessible_center "familyTool-phenix.ink.pen")
adb shell input swipe "$pen_x" "$pen_y" "$pen_x" "$pen_y" 1000
sleep 1
adb exec-out screencap -p > qt-android-tablet-gesture-settings.png
# Quick/full settings are width stops on the sidebar, not separate buttons.
# Derive the grip location from Accessibility and use a real border drag.
expect_full_settings() {
    refresh_accessibility
    python3 - "$1" <<'PYFULL'
import sys
import xml.etree.ElementTree as ET
names = [label for node in ET.parse("/tmp/canvas-ui.xml").iter("node")
         for label in (node.get("content-desc"), node.get("text"))]
full = any(label in ("Pin tool", "Unpin tool") for label in names)
assert full == (sys.argv[1] == "true"), ("Unexpected full settings visibility", full)
PYFULL
}
read -r quick_x grip_y < <(accessible_center "sidebarWidthGrip")
tap_accessible "sidebarWidthGrip"
expect_full_settings true
tap_accessible "sidebarWidthGrip"
expect_full_settings false
check_strokes 1
direction=1
if (( quick_x > 960 )); then direction=-1; fi
adb shell input swipe "$quick_x" "$grip_y" "$((quick_x+direction*620))" "$grip_y" 600
sleep 1
expect_full_settings true
adb exec-out screencap -p > qt-android-tablet-full-settings.png
read -r full_x grip_y < <(accessible_center "sidebarWidthGrip")
adb shell input swipe "$full_x" "$grip_y" "$((quick_x+direction*5))" "$grip_y" 600
sleep 1
expect_full_settings false
read -r restored_x _ < <(accessible_center "sidebarWidthGrip")
test "$quick_x" = "$restored_x"
adb exec-out screencap -p > qt-android-tablet-compact-settings.png
# Exercise the default accelerated path without enabling a hidden setting.
adb logcat -d | grep -F "Canvas contact renderer: GPU"
tap_accessible "allToolsButton"
# The library opens in the current ink category. Graphite has its own
# accessible tile, independent of whether it is pinned in the dock.
tap_accessible "library-tool-phenix.ink.pencil"
wait_landscape_frame qt-android-gpu-before.png
adb shell input swipe "$x1" "$((y2+140))" "$x2" "$((y2+140))" 600
sleep 2
check_strokes 2
adb logcat -d | grep -F "Graphite stroke path: GPU contact shader"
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
    last=json.loads(db.execute("SELECT data FROM object WHERE page=1 ORDER BY position DESC LIMIT 1").fetchone()[0])
    assert last["payload"]["texture"] is not None, "Expected a persisted graphite stroke"
PY
adb exec-out screencap -p > qt-android-gpu-graphite.png
# The notebook has three width stops. Exercise its actual expanded page
# browser instead of depending on which width was last used by the tool dock.
open_expanded_notebook() {
    if accessible_center "notebookPageSearch" >/dev/null 2>&1; then
        return 0
    fi
    if ! accessible_center "quickNotebookPage" >/dev/null 2>&1 &&
        ! accessible_center "narrowNotebookAdd" >/dev/null 2>&1; then
        tap_accessible "Notebook"
    fi
    if ! accessible_center "notebookPageSearch" >/dev/null 2>&1; then
        local grip_x grip_y direction=1
        read -r grip_x grip_y < <(accessible_center "sidebarWidthGrip")
        if (( grip_x > 960 )); then direction=-1; fi
        adb shell input swipe "$grip_x" "$grip_y" "$((grip_x+direction*620))" "$grip_y" 600
        sleep 1
        accessible_center "notebookPageSearch" >/dev/null
    fi
}
# Make the inked page inactive, then export via Qt and Android DocumentsUI.
# A copy containing only the active page must fail the full database comparison.
open_expanded_notebook
tap_accessible "quickNotebookPage"
adb exec-out run-as "$pkg" cat "$file" > "$tmp"
python3 - "$tmp" <<'PY'
import sqlite3,sys
with sqlite3.connect(sys.argv[1]) as db:
    assert db.execute("SELECT count(*) FROM page").fetchone() == (2,)
PY
open_expanded_notebook
wait_landscape_frame qt-android-notebook-expanded.png
tap_accessible "Page 1 actions"
accessible_center "pageContextCopy" >/dev/null
wait_landscape_frame qt-android-notebook-context.png
adb shell input keyevent KEYCODE_BACK
start_notebook_copy() {
    open_expanded_notebook
    tap_accessible "notebookHeaderShare"
    editor_pid="$(adb shell pidof -s "$pkg" | tr -d '\r')"
    tap_accessible "Save editable copy…"
}
start_notebook_copy
if [[ "$CANVAS_ANDROID_EXPECT_PAGE_SIZE" == 4096 ]]; then
    python3 nix/verify-android-notebook-copy.py --cancel "$pkg"
    wait_for_canvas
    start_notebook_copy
fi
python3 nix/verify-android-notebook-copy.py "$pkg" "$file" "${CANVAS_ANDROID_EXPECT_PAGE_SIZE:?}" "$editor_pid"
adb logcat -d | grep -F "Canvas notebook copy verified"
# Diagnostic comparison only, not a replacement for the accelerated smoke.
activity="$(adb shell cmd package resolve-activity --brief "$pkg" | tr -d '\r' | tail -1)"
adb shell am force-stop "$pkg"
if adb shell am start -a android.intent.action.MAIN -c android.intent.category.LAUNCHER -n "$activity" --es applicationArguments "--software-scenegraph"; then
    if wait_for_canvas; then
        sleep 2
        adb exec-out screencap -p > qt-android-software-diagnostic.png
        adb logcat -d | grep -F "Canvas diagnostic: software scenegraph requested" || echo "Software backend request not confirmed"
    else
        adb exec-out screencap -p > qt-android-software-not-ready.png
        diagnostic_pid="$(adb shell pidof -s "$pkg" | tr -d '\r' || true)"
        if [[ -n "$diagnostic_pid" ]]; then
            adb logcat -d --pid="$diagnostic_pid" | tail -80
        fi
        echo "::warning::Software diagnostic did not initialize a drawing surface; no valid comparison"
    fi
fi
rm -f "$tmp"
if adb logcat -d -b crash | grep -F "Process: $pkg" >/dev/null; then
    exit 1
fi
exit "$visual_status"
