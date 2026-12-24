"""What an agent sees and reaches of a real Hyprland desktop.

usage: share.py SHELL_MCP PICTURES

Runs in the virtual machine of share-vm.nix, whose share dialog picks what
/tmp/choice says. Two terminals named `mine` and `other` write what they are
told to files.
"""

import json
import os
import struct
import subprocess
import sys
import time
from pathlib import Path

from session import Client, saved

server, pictures = sys.argv[1], Path(sys.argv[2])


def join_session():
    """Take over the environment that a terminal in the session has."""
    pid = subprocess.check_output(["pgrep", "-o", "foot"], text=True).strip()
    for entry in Path(f"/proc/{pid}/environ").read_bytes().split(b"\0"):
        name, separator, value = entry.partition(b"=")
        if separator:
            os.environb[name] = value


def hyprctl(*arguments):
    # Its patience is too short for a slow virtual machine.
    for _ in range(30):
        answer = subprocess.run(["hyprctl", *arguments], text=True, stdout=subprocess.PIPE)
        if answer.returncode == 0:
            return answer.stdout
        time.sleep(1)
    raise AssertionError(f"hyprctl {arguments} failed")


def dispatch(action):
    answer = hyprctl("dispatch", action)
    assert answer.strip() == "ok", f"{action}: {answer}"


def wait_for_desktop():
    """Until both windows are there and Hyprland is no longer busy starting."""
    for _ in range(120):
        start = time.monotonic()
        titles = {window["title"] for window in json.loads(hyprctl("-j", "clients"))}
        if {"mine", "other"} <= titles and time.monotonic() - start < 1:
            return
        time.sleep(1)
    raise AssertionError("the desktop did not start")


def window(title):
    windows = json.loads(hyprctl("-j", "clients"))
    return next(window for window in windows if window["title"] == title)


def pick(choice):
    Path("/tmp/choice").write_text(choice)


def size(png):
    return struct.unpack(">II", png[16:24])


def shown(name, result):
    succeeded, text, images = result
    assert succeeded, text
    (pictures / f"{name}.png").write_bytes(images[0])
    print(name, size(images[0]), flush=True)
    return size(images[0])


def refused(result, reason):
    succeeded, text, _ = result
    assert not succeeded and reason in text, (reason, succeeded, text)
    print("refused:", text, flush=True)


def wait_for(path, text):
    for _ in range(100):
        if text in Path(path).read_text():
            return
        time.sleep(0.1)
    raise AssertionError(f"{path}: {Path(path).read_text()!r}, not {text!r}")


def tools(client):
    return {tool["name"] for tool in client.ask("tools/list", {})["tools"]}


def click(x, y):
    return {"do": "click", "at": [x, y]}


def visual():
    client = Client(server, "--visual")
    assert tools(client) == {"look", "stop"}, tools(client)
    pick("")
    refused(client.try_call("look"), "chose nothing")
    # A dialog that nobody answers closes by itself.
    pick("wait")
    refused(client.try_call("look"), "chose nothing")
    pick("window:mine")
    assert shown("window", client.try_call("look")) == tuple(window("mine")["size"])
    # Nothing changed since, and the picture is still there.
    shown("window-again", client.try_call("look"))
    # A picture for the person goes away with the share.
    succeeded, text, images = client.try_call("look", save=True)
    assert succeeded and not images, text
    file, size_saved = saved(text)
    assert size_saved == window("mine")["size"], size_saved
    client.call("stop")
    assert not file.parent.exists()
    # A window that does not move gives a first picture every time.
    for _ in range(5):
        client.call("stop")
        shown("window-shared-again", client.try_call("look"))
    client.process.stdin.write(
        '{"jsonrpc": "2.0", "id": 99, "method": "tools/call",'
        ' "params": {"name": "act", "arguments": {"steps": []}}}\n'
    )
    client.process.stdin.flush()
    assert "error" in json.loads(client.process.stdout.readline())
    client.call("stop")
    client.end()


def in_window():
    client = Client(server, "--input")
    assert tools(client) == {"look", "act", "stop"}, tools(client)
    act = lambda *steps: client.try_call("act", steps=list(steps))
    refused(act(click(5, 5)), "look")
    pick("window:mine")
    width, height = shown("mine", client.try_call("look"))
    middle = click(width // 2, height // 2)
    # Places also refer to a picture that only the person saw.
    client.call("look", save=True)
    shown("typed", act(middle, {"do": "type", "text": "Hello, äß!\n"}))
    wait_for("/tmp/mine", "Hello, äß!\n")

    refused(act(click(width + 40, 50)), "outside")
    refused(act(click(-5, 50)), "outside")
    for keys in ("ctrl+alt+t", "super+q"):
        refused(act({"do": "keys", "keys": keys}), "shortcut")
    assert not Path("/tmp/shortcut").exists()

    # The person goes to another window.
    dispatch('hl.dsp.focus({ window = "title:other" })')
    refused(act({"do": "type", "text": "lost\n"}), "does not have the keyboard")
    # And puts it over the shared one.
    dispatch('hl.dsp.window.float({ action = "on", window = "title:other" })')
    dispatch('hl.dsp.window.move({ x = 0, y = 0, window = "title:other" })')
    time.sleep(1)
    # The rest of the screen is free, so the shared window grew.
    refused(act(middle), "look again")
    left, top = window("mine")["at"]
    over = window("other")["at"]
    refused(act(click(max(over[0] - left, 0) + 30, max(over[1] - top, 0) + 30)), "cover")
    dispatch('hl.dsp.window.float({ action = "off", window = "title:other" })')
    time.sleep(1)
    shown("small-again", client.try_call("look"))
    # Then goes to another workspace.
    dispatch("hl.dsp.focus({ workspace = 5 })")
    refused(act(middle), "workspace")
    dispatch("hl.dsp.focus({ workspace = 1 })")
    client.call("stop")
    client.end()
    assert "lost" not in Path("/tmp/mine").read_text()
    assert Path("/tmp/other").read_text() == ""


def in_region():
    client = Client(server, "--input")
    act = lambda *steps: client.try_call("act", steps=list(steps))
    other = window("other")
    screen = json.loads(hyprctl("-j", "monitors"))[0]["name"]
    x, y = other["at"]
    pick(f"region:{screen}@{x + 20},{y + 20},200,100")
    assert shown("region", client.try_call("look")) == (200, 100)
    shown("region-clicked", act(click(100, 50)))
    # The terminal goes on outside the region.
    refused(act({"do": "type", "text": "lost\n"}), "not entirely")
    refused(act(click(100, 100)), "outside")
    client.call("stop")

    pick(f"screen:{screen}")
    assert shown("screen", client.try_call("look")) == (1280, 800)
    shown("screen-typed", act(click(x + 50, y + 50), {"do": "type", "text": "seen\n"}))
    wait_for("/tmp/other", "seen\n")
    client.end()


def ending():
    client = Client(server, "--input")
    pick("window:mine")
    shown("closing", client.try_call("look"))
    dispatch('hl.dsp.window.close({ window = "title:mine" })')
    time.sleep(2)
    refused(client.try_call("act", steps=[click(50, 50)]), "Sharing is over")
    # The next picture needs a new answer from the person.
    pick("window:other")
    file, _ = saved(client.call("look", save=True))
    subprocess.check_call(["systemctl", "--user", "restart", "xdg-desktop-portal-hyprland"])
    time.sleep(1)
    refused(client.try_call("look"), "Sharing is over")
    assert not file.parent.exists(), "the person ended the share"
    # Also when the agent's program is told to end instead of hanging up.
    file, _ = saved(client.call("look", save=True))
    client.process.terminate()
    assert client.process.wait(timeout=20) == 0
    assert not file.parent.exists()


join_session()
wait_for_desktop()
for test in (visual, in_window, in_region, ending):
    test()
    print(test.__name__, "passed", flush=True)
