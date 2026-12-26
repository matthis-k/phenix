const assert = require("node:assert/strict");
const test = require("node:test");
const {groupStreams} = require("../../../services/audio/AudioApplications.js");
const commands = require("../logic/SystemActionCommands.js");

test("matching streams from one app share an identity; media name and labels alone never merge apps", () => {
    const stream = (id, app, binary, name, title) => ({
        id, audio: {}, properties: {
            "application.id": app, "application.process.binary": binary,
            "application.name": name, "media.name": title
        }
    });
    const music = stream(1, "org.mozilla.firefox", "firefox", "Firefox", "Music");
    const speech = stream(2, "org.mozilla.firefox", "firefox", "Firefox", "Speech");
    const different = stream(3, "another.browser", "other", "Firefox", "Speech");
    const untracked = stream(4, "", "", "Firefox", "Music");
    const groups = groupStreams([music,speech,different,untracked,music]);
    assert.deepEqual(groups.map(g => [g.key, g.streams.map(s => s.id)]), [
        ["id:another.browser", [3]], ["id:org.mozilla.firefox", [1,2]]
    ]);
    assert.ok(groups[1].names.includes("firefox"));
    assert.deepEqual(groupStreams([different]).find(g => g.key === groups[1].key), undefined);
});
test("binary fallback groups only current streams with real audio", () => {
    const props = {"application.process.binary":"firefox", "application.name":"Firefox"};
    const groups = groupStreams([{ id:1, properties:props }, { id:2, properties:props, audio: {} }]);
    assert.equal(groups[0].key, "binary:firefox");
    assert.deepEqual(groups[0].streams.map(s => s.id), [2]);
});
test("only typed system commands map to a fixed handler", () => {
    assert.equal(commands.payload({ verb:"brightness", target:"101" }), null);
    assert.equal(commands.payload({ verb:"screenshot", target:"--invalid" }), null);
    assert.equal(commands.payload({ verb:"session", target:"arbitrary-command" }), null);
    assert.deepEqual(commands.payload({ verb:"brightness", target:"70" }), { service:"brightness", op:"set", value:70 });
    assert.deepEqual(commands.screenshotCommand("screen"), ["grimblast","--notify","copysave","output"]);
});
