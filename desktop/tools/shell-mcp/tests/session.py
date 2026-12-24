"""One session with the real server, compositor and a real shell.

usage: session.py SHELL_MCP QUICKSHELL ACCESSIBILITY [ARGUMENT...]
       session.py --phenix SHELL_MCP [ARGUMENT...]

The first form uses the small shell in shell.qml. The second one uses the
Phenix shell that the packaged server starts.
"""

import base64
import json
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path


class Client:
    def __init__(self, *command):
        self.process = subprocess.Popen(
            command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True
        )
        self.last = 0
        self.ask(
            "initialize",
            {
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": {"name": "session-test", "version": "1"},
            },
        )
        self.send({"method": "notifications/initialized"})

    def send(self, message):
        self.process.stdin.write(json.dumps({"jsonrpc": "2.0", **message}) + "\n")
        self.process.stdin.flush()

    def ask(self, method, params):
        self.last += 1
        self.send({"id": self.last, "method": method, "params": params})
        for line in self.process.stdout:
            answer = json.loads(line)
            if answer.get("id") == self.last:
                assert "error" not in answer, answer
                return answer["result"]
        raise AssertionError(f"the server exited during {method}")

    def try_call(self, tool, /, **arguments):
        """(succeeded, text, images)"""
        result = self.ask("tools/call", {"name": tool, "arguments": arguments})
        content = result["content"]
        return (
            not result.get("isError"),
            "\n".join(c["text"] for c in content if c["type"] == "text"),
            [base64.b64decode(c["data"]) for c in content if c["type"] == "image"],
        )

    def call(self, tool, /, **arguments):
        ok, text, _ = self.try_call(tool, **arguments)
        assert ok, text
        return text

    def act(self, *steps):
        return self.call("act", steps=list(steps))

    def refuse(self, *steps):
        ok, text, _ = self.try_call("act", steps=list(steps))
        assert not ok, text
        return text

    def end(self):
        self.process.stdin.close()
        assert self.process.wait(timeout=20) == 0


def click(name, **more):
    return {"do": "click", "on": {"name": name}, **more}


def saved(text):
    """A picture for the person: private, and only its path for the agent."""
    answer = json.loads(text)
    file = Path(answer["path"])
    assert file.read_bytes().startswith(b"\x89PNG") and file.stat().st_size == answer["bytes"]
    assert file.stat().st_mode & 0o777 == 0o600, "nobody else can read it"
    assert file.parent.stat().st_mode & 0o777 == 0o700, "nobody else can list them"
    return file, answer["size"]


def small(client, directory):
    assert not client.try_call("look")[0], "there is nothing to look at yet"
    screen = client.call(
        "open", size=[800, 600], readable=[directory], environment={"GIVEN": "yes"}
    )
    # The panel is 400x300, 100 from the left and 50 from the bottom.
    assert re.search(r'"Pressed 0" \[100,250 ', screen), screen
    # Rows outside the window are not on the screen.
    assert '"Row 0"' in screen and '"Row 9"' not in screen, screen

    screen = client.act(click("Pressed 0"), click("Pressed 1"))
    assert '"Pressed 2"' in screen and "hovered" in screen, screen
    screen = client.act({"do": "hover", "on": {"at": [700, 100]}})
    assert "hovered" not in screen, screen

    left, top, width, height = map(
        int, re.search(r'"Level".* \[(\d+),(\d+) (\d+)x(\d+)\]', screen).groups()
    )
    middle = top + height // 2
    screen = client.act(
        {
            "do": "drag",
            "from": {"at": [left + 10, middle]},
            "to": {"at": [left + width - 1, middle]},
        }
    )
    assert "100.00 of 100.00" in screen, screen

    screen = client.act(
        click("Field"), {"do": "type", "text": "Ctrl+a é日"}, {"do": "keys", "keys": "Home x"}
    )
    assert '= "xCtrl+a é日"' in screen, screen
    screen = client.act({"do": "keys", "keys": "ctrl+shift+k"})
    assert "chord ctrl+shift+k" in screen, screen
    screen = client.act({"do": "keys", "keys": "ctrl+a BackSpace"})
    assert '"Field" focused' in screen or '= ""' in screen, screen

    client.act(
        {"do": "scroll", "on": {"name": "Row 1"}, "direction": "down", "times": 30},
        {"do": "wait_for", "shown": "Row 19"},
    )

    # A menu is a window of its own.
    screen = client.act(click("Pressed 2", button="right"))
    assert re.search(r'"Menu entry" \[350,270 120x40\]', screen), screen
    screen = client.act(click("Menu entry"))
    assert "Menu entry" not in screen and "7.00 of" in screen, screen

    problem = client.refuse(
        {"do": "wait_for", "shown": "never", "seconds": 0.2}, click("Pressed 2")
    )
    assert "step 1" in problem and '"Pressed 2"' in problem, problem
    assert "outside" in client.refuse({"do": "click", "on": {"at": [800, 0]}})
    assert "nothing on the screen" in client.refuse(click("nowhere"))
    assert "elements are called" in client.refuse(click("Row"))
    assert "is not a key" in client.refuse({"do": "keys", "keys": "Escpe"})

    ok, text, images = client.try_call("look")
    assert ok and images[0].startswith(b"\x89PNG"), text

    ok, text, images = client.try_call("look", save=True)
    assert ok and not images, text
    file, size = saved(text)
    assert size == [800, 600], size

    # The person's environment stays out, what was asked for gets in.
    output = client.call("run", command='echo "[$SECRET_KEY] [$GIVEN] [$HOME]"')
    assert "[] [yes] [" in output and f"[{os.environ['HOME']}]" not in output, output
    ok, output, _ = client.try_call("run", command="echo problem >&2; exit 3")
    assert not ok and "problem" in output and "status 3" in output, output
    assert "still running" in client.call("run", command="sleep 5", seconds=0.1)

    client.call("run", command="pkill -x quickshell || pkill quickshell; true")
    ok, text, _ = client.try_call("act", steps=[{"do": "wait", "ms": 500}])
    assert not ok and "exited" in text, text
    assert not client.try_call("look")[0], "the session ended with the shell"
    return file


def reload(client, directory):
    """The shell of a checkout, which reloads when a file changes."""
    configuration = Path(directory, "configs/phenix-shell/shell.qml")
    configuration.parent.mkdir(parents=True)
    text = Path(directory, "shell.qml").read_text()
    configuration.write_text(text)
    client.call("open", source=directory, readable=[directory])
    configuration.write_text(text.replace('"Pressed "', '"Changed "'))
    client.act({"do": "wait_for", "shown": "Changed 0"})
    configuration.write_text("nonsense")
    client.act({"do": "wait", "ms": 1000})
    assert "ERROR" in client.call("log", containing="ERROR")


def phenix(server, *arguments):
    client = Client(server, *arguments)
    client.call("open")
    screen = client.act(click("Quick Settings"))
    assert "Shut down" in screen, screen
    # Loaded pages beside the open one are not on the screen.
    assert screen.count("Do Not Disturb\"") == 1, screen
    client.act(click("Quick Settings"))

    client.call("run", command="notify-send 'From a test' Text")
    screen = client.act(click("Notifications"))
    assert "From a test" in screen, screen
    client.act(click("Notifications"))

    assert "target launcher" in client.call("run", command="phenix-shell ipc show")
    client.call("run", command="phenix-shell ipc call launcher toggle")
    screen = client.act({"do": "type", "text": "4+6"})
    assert '= "4+6"' in screen, screen
    ok, screen, images = client.try_call("look")
    assert ok and images, screen
    client.end()
    print("shell-mcp with Phenix: PASS")


def main(server, quickshell, accessibility, *arguments):
    with tempfile.TemporaryDirectory() as directory:
        os.environ["SECRET_KEY"] = "secret"
        fixture = Path(directory, "shell.qml")
        fixture.write_text(Path(__file__).with_name("shell.qml").read_text())
        shell = Path(directory, "shell")
        shell.write_text(
            "#!/bin/sh\n"
            'if [ "$PHENIX_DEV" = 1 ]; then set -- -p "$PHENIX_DE_ROOT/configs/phenix-shell/shell.qml"\n'
            f"else set -- -p {fixture}; fi\n"
            f'exec {quickshell} "$@"\n'
        )
        shell.chmod(0o755)
        client = Client(
            server, "--shell", str(shell), "--accessibility", accessibility, *arguments
        )
        picture = small(client, directory)
        reload(client, directory)
        assert picture.exists(), "it outlives its session"
        client.end()
        assert not picture.parent.exists(), "it goes with the server"
    print("shell-mcp session: PASS")


if __name__ == "__main__":
    if sys.argv[1] == "--phenix":
        phenix(*sys.argv[2:])
    else:
        main(*sys.argv[1:])
