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

    def accepts(self, tool, /, **arguments):
        """Whether the server accepts the arguments."""
        try:
            return self.call(tool, **arguments)[0]
        except AssertionError:
            return False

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


def text(wanted, **more):
    return {"type": "text", "text": wanted, **more}


def wait_for(condition, **more):
    return {"do": "wait_for", "for": condition, **more}


def expect(condition, **more):
    return {"do": "expect", "that": condition, **more}


def saved(text):
    """A picture for the person: private, and only its path for the agent."""
    answer = json.loads(text)
    file = Path(answer["path"])
    assert file.read_bytes().startswith(b"\x89PNG") and file.stat().st_size == answer["bytes"]
    assert file.stat().st_mode & 0o777 == 0o600, "nobody else can read it"
    assert file.parent.stat().st_mode & 0o777 == 0o700, "nobody else can list them"
    return file, answer["size"]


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
    client.act(wait_for(text("later")), wait_for(text("<Esc>"), **{"not": True}))
    problem = client.refuse(wait_for(text("never"), seconds=0.2), keys("ggdG"))
    assert "after 0.2 seconds" in problem and "never" in problem, problem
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

    # One window with its border, by itself or in the middle of a chain.
    for part in ({"window": 0}, {"buffer": windows[1]["buffer"], "text_only": True}):
        ok, texts, images = client.call("look", **part)
        lines = texts[0].split("\n")
        assert ok and len(lines) == 6 and len(lines[0]) == 22 and "Pick" in lines[0], texts
        assert len(images) == (0 if "text_only" in part else 1)
    assert not client.call("look", buffer=9999)[0]
    started = time.monotonic()
    ok, texts, images = client.call(
        "act",
        steps=[
            keys("i"),
            {"do": "type", "text": "<on", "interval_ms": 100},
            {"do": "look", "window": 0},
            {"do": "keys", "keys": "ce<Esc>", "interval_ms": 100},
        ],
    )
    assert ok and time.monotonic() - started > 0.6, texts
    assert "<once" in texts[0] and texts[2] == "Step 3:" and len(images) == 1, texts
    assert "<on" in texts[3] and "<once" not in texts[3], "a look shows its own moment"

    conditions(client)

    ok, texts, _ = client.call("lua", code="local a = 1\nreturn {n = a + 1}, 'x', nil, print")
    assert ok, texts
    assert texts[0].split("\n")[:3] == ['{"n":2}', '"x"', "null"], texts
    assert "function" in texts[0], "what JSON cannot hold is described"
    assert client.call("lua", code="vim.g.mark = 7")[:2] == (True, [""])
    assert client.call("lua", code="return vim.g.mark")[1] == ["7"]
    for code, reason in (("return (", "expected"), ("error('told you')", "told you")):
        ok, texts, _ = client.call("lua", code=code)
        assert not ok and reason in texts[0], texts

    ok, texts, images = client.call("look")
    assert ok and images[0].startswith(b"\x89PNG"), texts

    # A picture for the person costs the agent only a path.
    ok, texts, images = client.call("look", save=True)
    assert ok and len(texts) == 1 and not images, texts
    whole, size = saved(texts[0])
    ok, texts, images = client.call("act", steps=[{"do": "look", "window": 0, "save": True}])
    assert ok and texts[2] == "Step 1:" and not images, texts
    part, smaller = saved(texts[3])
    assert part != whole and smaller[0] < size[0], (size, smaller)
    assert not client.call("look", save=True, text_only=True)[0], "there is no picture to save"

    _, state = client.act({"do": "resize", "size": [100, 30]})
    assert state["size"] == [100, 30], state

    client.call("lua", code="vim.keymap.set('n', 'gq', '<Cmd>qa!<CR>')")
    ok, texts, _ = client.call("act", steps=[keys("gq"), expect(text("x"))])
    assert not ok and "step 2: Neovim exited early" in texts[0], texts
    ok, texts, _ = client.call("act", steps=[keys(":qa!<CR>")])
    assert ok and "session is over" in texts[0], texts
    assert not client.call("look")[0], "the session ended with the editor"
    assert whole.exists(), "a picture outlives its session"
    return whole


def conditions(client):
    client.act(
        expect({"type": "window", "title": "Pick", "current": True}),
        expect({"type": "window", "title": "Pick", "filetype": "none"}, **{"not": True}),
        expect({"type": "mode", "mode": "normal"}),
        expect({"type": "lua", "code": "return 1 < 2"}),
        expect(text("Pick", window=0)),
        expect(text("[No Name]")),
        expect(text("[No Name]", window=0), **{"not": True}),
    )
    assert "does not hold" in client.refuse(expect({"type": "mode", "mode": "insert"}))
    assert "still holds" in client.refuse(expect(text("Pick"), **{"not": True}))
    assert "name something" in client.refuse(expect({"type": "window"}))
    assert "told you" in client.refuse(expect({"type": "lua", "code": "error('told you')"}))

    # An event counts from the start of the chain, each occurrence once.
    fire = keys(":doautocmd User Ready<CR>")
    ready = {"type": "event", "event": "User", "pattern": "Ready"}
    client.act(expect(ready, **{"not": True}), fire, {"do": "wait", "ms": 200}, wait_for(ready))
    problem = client.refuse(fire, wait_for(ready), wait_for(ready, seconds=0.2))
    assert problem.startswith("step 3"), problem
    assert "step 1" in client.refuse(expect(ready)), "events of an earlier chain are over"
    problem = client.refuse(wait_for({"type": "event", "event": "NoSuchEvent"}))
    assert "cannot listen" in problem and "NoSuchEvent" in problem, problem
    ok, texts, _ = client.call(
        "lua", code="return pcall(vim.api.nvim_get_autocmds, {group = 'nvim-mcp'})"
    )
    assert ok and texts[0].startswith("false"), "nothing stays behind"

    ok = client.accepts("act", steps=[{"do": "look", "windw": 0}])
    assert not ok, "a misspelled field is refused"


SCENARIO = """
local function write(text)
  return { keys("i"), input(text), keys("<Esc>") }
end
return scenario("%s", {
  expect("from a file"),
  keys("gg0"),
  write("<b> "),
  look(),
  lua("vim.g.ready = true"),
  wait_for({ type = "lua", code = "return vim.g.ready" }),
  expect_no("nowhere"),
  %s
}, { size = { 60, 10 }, files = { ["sub/a.txt"] = "from a file" }, arguments = { "sub/a.txt" } })
"""


def scenarios(client, command, directory):
    directory = Path(directory) / "scenarios"
    directory.mkdir()
    good, bad = directory / "a-good.lua", directory / "b-bad.lua"
    good.write_text(SCENARIO % ("good", 'expect("<b> from a file")'))
    bad.write_text(SCENARIO % ("bad", 'expect("absent")'))
    line = 1 + bad.read_text().split("\n").index('  expect("absent")')

    ok, texts, images = client.call("play", file=str(good))
    assert ok and texts[0].startswith("PASS good") and len(images) == 1, texts
    ok, texts, images = client.call("play", file=str(bad))
    assert not ok and f"b-bad.lua:{line}: this does not hold" in texts[0], texts
    assert "<b> from a file" in texts[-1] and len(images) == 2, texts

    pictures = directory / "pictures"
    done = subprocess.run(
        [*command, "play", "--artifacts", pictures, directory], capture_output=True, text=True
    )
    assert done.returncode == 1 and "PASS good" in done.stdout and "FAIL bad" in done.stdout, done
    assert (pictures / "b-bad" / "failure.png").exists(), "a failure leaves a picture"
    assert len(list((pictures / "a-good").iterdir())) == 1
    assert subprocess.run([*command, "play", good], capture_output=True).returncode == 0

    good.write_text("return scenario('x', { kyes('a') })")
    ok, texts, _ = client.call("play", file=str(good))
    assert not ok and "kyes" in texts[0], texts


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
        command = [server, "--editor", editor, *arguments]
        client = Client(*command)
        picture = isolated(client, directory)
        scenarios(client, command, directory)
        attached(client, editor, directory)

        # Ending the server ends its editor.
        client.call("open")
        client.process.stdin.close()
        assert client.process.wait(timeout=20) == 0
        assert not picture.parent.exists(), "saved pictures go with the server"

        # Also when it is told to end in the middle of a call.
        client = Client(*command)
        client.call("open")
        file, _ = saved(client.call("look", save=True)[1][0])
        wait = {"name": "act", "arguments": {"steps": [{"do": "wait", "ms": 60000}]}}
        client.send({"id": 99, "method": "tools/call", "params": wait})
        time.sleep(0.5)
        client.process.terminate()
        assert client.process.wait(timeout=20) == 0
        assert not file.parent.exists()
    print("nvim-mcp session: PASS")


if __name__ == "__main__":
    if sys.argv[1] == "--phenix":
        phenix(*sys.argv[2:])
    else:
        main(*sys.argv[1:])
