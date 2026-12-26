#!/usr/bin/env python3
"""Exercise the platform's document picker and compare every table in the published backup."""
import re
import sqlite3
import subprocess
import sys
import tempfile
import time
from pathlib import Path
import xml.etree.ElementTree as ET

STAGING = "no_backup/notebook-copies"


def adb(*args):
    return subprocess.check_output(["adb", *args])


def picker_tree():
    adb("shell", "uiautomator", "dump", "/sdcard/canvas-picker.xml")
    return ET.fromstring(adb("exec-out", "cat", "/sdcard/canvas-picker.xml"))


def control(label, matches):
    for _ in range(12):
        for node in picker_tree().iter("node"):
            if (node.get("package", "").endswith(".documentsui")
                    and node.get("enabled") == "true" and matches(node)):
                return node
        time.sleep(0.25)
    raise RuntimeError(f"Android document picker did not expose {label}")


def tap(node):
    left, top, right, bottom = map(int, re.findall(r"\d+", node.attrib["bounds"]))
    assert right > left and bottom > top, f"Empty picker control: {node.attrib}"
    adb("shell", "input", "tap", str((left + right) // 2), str((top + bottom) // 2))


def name_copy_in_downloads(name):
    def filename(node):
        return node.get("class") == "android.widget.EditText"

    tree = picker_tree()
    # Tablet DocumentsUI can show permanent roots or a collapsible drawer.
    # Its toolbar breadcrumb identifies the directory when it is already open.
    in_downloads = any(
        any(child.get("text") == "Downloads" for child in node.iter("node"))
        for node in tree.iter("node") if node.get("resource-id", "").endswith(("/toolbar", "/dir_breadcrumb")))
    if not in_downloads:
        drawer = next((node for node in tree.iter("node") if node.get("content-desc", "").casefold()
                       in {"show roots", "open navigation drawer", "show navigation drawer"}), None)
        if drawer is not None:
            tap(drawer)
        tap(control("Downloads location", lambda n: n.get("text") == "Downloads"))

    field = control("filename field", filename)
    tap(field)
    # The AOSP and Google keyboards differ in their handling of Ctrl+A and
    # whether the extension is selected. Clear the complete existing value.
    adb("shell", "input", "keyevent", "KEYCODE_MOVE_END", *(["KEYCODE_DEL"] * (len(field.get("text", "")) + 1)))
    adb("shell", "input", "text", name)
    entered = control("edited filename", filename).get("text")
    assert entered == name, f"DocumentsUI filename is {entered!r}, expected {name!r}"
    tap(control("Save button", lambda n: n.get("resource-id", "").endswith("/button_save")
                or any(n.get(key, "").casefold() == "save" for key in ("content-desc", "text"))))


def rows(path):
    with sqlite3.connect(path.as_uri() + "?mode=ro", uri=True) as db:
        assert db.execute("PRAGMA integrity_check").fetchall() == [("ok",)]
        assert not db.execute("PRAGMA foreign_key_check").fetchall()
        names = [name for (name,) in db.execute(
            "SELECT name FROM sqlite_schema WHERE type='table' AND name NOT LIKE 'sqlite_%'")]
        return {name: sorted(db.execute('SELECT * FROM "' + name.replace('"', '""') + '"'), key=repr)
                for name in names}


def stop_background_editor(package, pid):
    # Keep the system picker and its result alive, just as on a low-memory
    # device. Force-stopping a package would discard its activity record.
    for _ in range(10):
        adb("shell", "am", "kill", "--user", "current", package)
        time.sleep(0.5)
        running = subprocess.run(["adb", "shell", "pidof", package], capture_output=True)
        if running.returncode == 1 and not running.stdout.strip():
            print(f"Background editor {pid} stopped while DocumentsUI was open")
            return
    raise RuntimeError(f"Could not stop the background editor {pid}")


def check_staging(package):
    control("filename field", lambda n: n.get("class") == "android.widget.EditText")
    staged = adb("shell", "run-as", package, "ls", STAGING).decode().splitlines()
    assert len(staged) == 1 and staged[0].endswith(".canvas"), f"Unexpected staged files: {staged}"


def cancel_copy(package):
    check_staging(package)
    # Back can first hide the soft keyboard. Never send the next Back to Canvas.
    for _ in range(3):
        if not any(n.get("package", "").endswith(".documentsui") for n in picker_tree().iter("node")):
            break
        adb("shell", "input", "keyevent", "KEYCODE_BACK")
        time.sleep(0.5)
    for _ in range(20):
        if not adb("shell", "run-as", package, "ls", STAGING).strip():
            assert b"Canvas notebook copy verified" not in adb("logcat", "-d")
            print("Picker canceled, staged copy removed without acknowledging a save")
            return
        time.sleep(0.5)
    raise RuntimeError("Canceling the picker left an unfinished export")


def verify(package, notebook, page_size, editor_pid):
    name = f"canvas-qa-{page_size}.canvas"
    check_staging(package)
    problem = "no matching file in Downloads"
    with tempfile.TemporaryDirectory() as tmp:
        source, copy = (Path(tmp) / s for s in ("source.canvas", "copy.canvas"))
        source.write_bytes(adb("exec-out", "run-as", package, "cat", notebook))
        expected = rows(source)
        assert len(expected["page"]) >= 2, "Fixture must include an inactive page"
        _, identity, title, active = expected["notebook"][0]
        inactive = [page for page, *_ in expected["object"] if page != active]
        assert len(inactive) >= 2, "Missing inactive ink and graphite"
        if page_size == "16384":
            stop_background_editor(package, editor_pid)
            # A fresh default on restart detects an export of the wrong notebook.
            adb("shell", "run-as", package, "mv", notebook, "files/before-picker.canvas")
        name_copy_in_downloads(name)
        for _ in range(30):
            paths = adb("shell", "find", "/sdcard/Download/", "-maxdepth", "1",
                        "-type", "f", "-name", name).decode().splitlines()
            if len(paths) == 1:
                copy.write_bytes(adb("exec-out", "cat", paths[0]))
                problem = f"{paths[0]} contains {copy.stat().st_size} bytes"
                if copy.stat().st_size and not adb("shell", "run-as", package, "ls", STAGING).strip():
                    try:
                        actual = rows(copy)
                    except (sqlite3.DatabaseError, AssertionError) as error:
                        problem += f", SQLite validation failed: {error!r}"
                        time.sleep(0.5)
                        continue
                    # A copy is a notebook of its own.
                    copied = actual["notebook"][0][1]
                    assert copied != identity, "The copy has the ID of its original"
                    expected["notebook"] = [(1, copied, title, active)]
                    assert actual == expected, "The provider copy differs from the pre-picker notebook"
                    if page_size == "16384":
                        new_pid = adb("shell", "pidof", "-s", package).decode().strip()
                        assert new_pid and new_pid != editor_pid, "Editor process was not recreated"
                        print(f"Result delivered to restarted editor {new_pid}")
                    print(f"Android {page_size}-byte pages: reopened editable backup, "
                          f"{len(actual['notebook_page'])} pages, {len(actual)} tables identical")
                    return
            time.sleep(0.5)
    listing = adb("shell", "ls", "-l", "/sdcard/Download/").decode()
    raise RuntimeError(f"Could not reopen {name}: {problem}. Downloads listing:\n{listing}")


if __name__ == "__main__":
    if sys.argv[1] == "--cancel":
        cancel_copy(sys.argv[2])
    else:
        verify(*sys.argv[1:])
