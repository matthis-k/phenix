"""One session with the real server and a real editor.

usage: session.py NVIM_MCP NVIM [FONT...]
       session.py --phenix NVIM_MCP

The first form takes any Neovim. The second one uses the Phenix editor that
the packaged server starts.
"""

import base64
import json
import os
import subprocess
import sys
import tempfile
import time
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

    def call(self, tool, /, **arguments):
        """(succeeded, texts, images)"""
        result = self.ask("tools/call", {"name": tool, "arguments": arguments})
        content = result["content"]
        return (
            not result.get("isError"),
            [c["text"] for c in content if c["type"] == "text"],
            [base64.b64decode(c["data"]) for c in content if c["type"] == "image"],
        )

    def act(self, *steps):
        ok, texts, _ = self.call("act", steps=list(steps))
        assert ok, texts
        return texts[0], json.loads(texts[1])

    def refuse(self, *steps):
        ok, texts, _ = self.call("act", steps=list(steps))
        assert not ok, texts
        return texts[0]

    def inspect(self, topic):
        ok, texts, _ = self.call("inspect", topic=topic)
        assert ok, texts
        return json.loads(texts[0])


def keys(text):
    return {"do": "keys", "keys": text}


def isolated(client, directory):
    ok, _, _ = client.call("look")
    assert not ok, "there is nothing to look at yet"

    ok, texts, _ = client.call("open", size=[80, 20], environment={"GIVEN": "yes"})
    assert ok, texts
    assert json.loads(texts[1])["size"] == [80, 20], texts

    # Typed text is literal, keys are notation.
    screen, state = client.act(keys("i"), {"do": "type", "text": "a <Esc> b\n日本 end"})
    assert "a <Esc> b\n日本 end" in screen and state["mode"] == "insert", (screen, state)
    screen, state = client.act(keys("<Esc>"), {"do": "click", "text": "end"})
    assert state["mode"] == "normal" and state["cursor"] == [5, 1], state

    # The person's environment stays out, what was asked for gets in.
    probe = "[$SECRET_KEY, $GIVEN, $HOME ==# '%s']" % os.environ["HOME"]
    screen, _ = client.act(keys(f":echo {probe}<CR>"))
    assert "['', 'yes', 0]" in screen, screen

    # A half-typed command must not hang the session.
    _, state = client.act(keys("r"))
    assert state["doing"] == "waiting for a key", state
    ok, texts, _ = client.call("inspect", topic="windows")
    assert not ok and "waits for a key" in texts[0], texts
    _, state = client.act(keys("<Esc>"))
    assert state["doing"] == "idle", state

    # Input counts as handled only when the slow command behind it is done.
    screen, _ = client.act(keys(":lua vim.uv.sleep(800) print('slow' .. 'ly')<CR>"))
    assert "slowly" in screen, screen

    # Text that comes later can be waited for.
    client.act(keys(":call timer_start(600, {-> setline(1, 'la' . 'ter')})<CR>"))
    client.act({"do": "wait_for", "shown": "later"}, {"do": "wait_for", "gone": "<Esc>"})
    problem = client.refuse(
        {"do": "wait_for", "shown": "never", "seconds": 0.2}, keys("ggdG")
    )
    assert "did not appear" in problem, problem
    assert "later" in client.act()[0], "nothing runs after a failure"
    assert "outside" in client.refuse({"do": "click", "at": [80, 0]})
    assert "not on the screen" in client.refuse({"do": "click", "text": "nowhere"})

    float_window = (
        ":lua vim.api.nvim_open_win(0, true, {relative='editor', row=3, col=10,"
        " width=20, height=4, border='single', title='Pick'})<CR>"
    )
    client.act(keys(float_window))
    windows = client.inspect("windows")
    assert [w.get("title") for w in windows] == [None, "Pick"], windows
    assert windows[1]["current"] and windows[1]["at"] == [10, 3], windows
    client.act(keys(":nnoremap <buffer> gz :<lt>CR>| echomsg 'noted'<CR>"))
    assert "noted" in client.inspect("messages")["messages"]
    client.act(keys(":lua vim.keymap.set('n', 'gz', 'j', {buffer=0, desc='Go on'})<CR>"))
    assert {"keys": "gz", "does": "Go on", "scope": "buffer"} in client.inspect("keys")

    ok, texts, images = client.call("look")
    assert ok and images[0].startswith(b"\x89PNG"), texts

    _, state = client.act({"do": "resize", "size": [100, 30]})
    assert state["size"] == [100, 30], state

    ok, texts, _ = client.call("act", steps=[keys(":qa!<CR>"), keys("x")])
    assert ok and "exited" in texts[0], texts
    assert not client.call("look")[0], "the session ended with the editor"


def attached(client, editor, directory):
    """Somebody else's editor keeps its size and outlives the session."""
    socket = Path(os.environ["XDG_RUNTIME_DIR"]) / "some-nvim.1.0"
    person = subprocess.Popen(
        [editor, "--clean", "--headless", "--listen", str(socket)], cwd=directory
    )
    try:
        deadline = time.monotonic() + 30
        while not socket.exists():
            assert time.monotonic() < deadline, "the editor did not listen"
            time.sleep(0.05)
        _, texts, _ = client.call("attach")
        assert json.loads(texts[0])["running"] == [str(socket)], texts
        ok, texts, _ = client.call("attach", socket=str(socket))
        assert ok, texts
        client.act(keys("ihello<Esc>"))
        assert "size" in client.refuse({"do": "resize", "size": [50, 20]})
        client.call("close")
        ask = [editor, "--server", str(socket), "--remote-expr"]
        line = subprocess.run([*ask, "getline(1)"], capture_output=True, text=True, timeout=20)
        assert "hello" in line.stdout + line.stderr, line
        screens = subprocess.run(
            [*ask, "len(nvim_list_uis())"], capture_output=True, text=True, timeout=20
        )
        assert "0" in screens.stdout + screens.stderr, "leaving also ends the second screen"
    finally:
        person.kill()
        person.wait()


def phenix(server):
    client = Client(server)
    ok, texts, images = client.call("open")
    assert ok, texts
    client.act(keys(":Phenix<CR>"), keys("<Esc>"))
    client.act(keys(":lua vim.notify('from a test', vim.log.levels.WARN, {title='Title'})<CR>"))
    notifications = client.inspect("messages")["notifications"]
    seen = [(n["level"], n.get("title"), n["message"]) for n in notifications]
    assert ("warn", "Title", "from a test") in seen, seen
    ok, texts, images = client.call("look")
    assert ok and images, texts
    client.process.stdin.close()
    assert client.process.wait(timeout=20) == 0
    print("nvim-mcp with Phenix: PASS")


def main(server, editor, *fonts):
    with tempfile.TemporaryDirectory() as directory:
        os.environ["SECRET_KEY"] = "secret"
        os.environ["XDG_RUNTIME_DIR"] = directory
        arguments = [argument for font in fonts for argument in ("--font", font)]
        client = Client(server, "--editor", editor, *arguments)
        isolated(client, directory)
        attached(client, editor, directory)

        # Ending the server ends its editor.
        client.call("open")
        client.process.stdin.close()
        assert client.process.wait(timeout=20) == 0
    print("nvim-mcp session: PASS")


if __name__ == "__main__":
    if sys.argv[1] == "--phenix":
        phenix(*sys.argv[2:])
    else:
        main(*sys.argv[1:])
