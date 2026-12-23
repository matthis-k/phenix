"""One session with the real server and the real application.

usage: session.py CANVAS_MCP PHENIX_CANVAS
"""

import base64
import json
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

    def call(self, tool, /, **arguments):
        """(succeeded, text, images)"""
        result = self.ask("tools/call", {"name": tool, "arguments": arguments})
        content = result["content"]
        return (
            not result.get("isError"),
            "\n".join(c["text"] for c in content if c["type"] == "text"),
            [base64.b64decode(c["data"]) for c in content if c["type"] == "image"],
        )


def session(server, app, scenarios):
    client = Client(server, "--app", app, "--scenarios", str(scenarios))
    pen = {"do": "pen", "points": [[400, 300], [700, 500]]}

    ok, _, _ = client.call("look")
    assert not ok, "there is nothing to look at yet"

    ok, text, images = client.call("act", steps=[{**pen, "frames": 2}])
    assert ok, text
    assert json.loads(text)["state"]["objects"]["count"] == 1, text
    assert len(images) == 2, "frames show the stroke developing"

    _, _, images = client.call("look")
    assert images[0].startswith(b"\x89PNG"), "look returns a picture"

    ok, text, _ = client.call("act", steps=[{"do": "pen", "points": [[9000, 1]]}, pen])
    assert not ok and "outside" in text, text
    assert json.loads(text)["state"]["objects"]["count"] == 1, "nothing runs after a failure"

    # Neither a test that cannot fail nor one that does not hold is saved.
    for expect in (None, {"objects.count": 77}):
        ok, text, _ = client.call("save_scenario", name="line", description="x", expect=expect)
        assert not ok, text
    ok, text, _ = client.call("save_scenario", name="../line", description="x", expect={"error": ""})
    assert not ok, "a scenario stays in its directory"
    assert list(scenarios.iterdir()) == [], "a refused scenario leaves nothing behind"

    line = {"name": "line", "description": "A stroke stays", "expect": {"objects.count": 1}}
    ok, text, _ = client.call("save_scenario", **line)
    assert ok, text
    saved = json.loads((scenarios / "line.json").read_text())
    assert [step["do"] for step in saved["steps"]] == ["pen", "expect"], saved
    ok, text, _ = client.call("save_scenario", **line)
    assert not ok, "an existing scenario is only replaced on request"
    ok, text, _ = client.call("replay_scenario", name="line")
    assert ok, text

    ok, text, _ = client.call("open", window=[900, 700])
    assert ok, text
    _, text, _ = client.call("inspect", topic="state")
    assert json.loads(text)["state"]["objects"]["count"] == 0, "open starts over"

    client.process.stdin.close()
    assert client.process.wait(timeout=20) == 0


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as directory:
        session(sys.argv[1], sys.argv[2], Path(directory))
    print("canvas-mcp session: PASS")
