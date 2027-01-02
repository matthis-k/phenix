const assert = require("node:assert/strict");
const test = require("node:test");
const files = require("../providers/FileIntent.js");
const web = require("../providers/WebProvider.js");
const arbiter = require("../logic/IntentArbitration.js");
test("directory filters cannot escape the requested anchor or turn a query into an option", () => {
    const home = "/home/m";
    const i = files.request('~/Documents --notes', home, []);
    assert.deepEqual(i, { mode:"directory", folder:"/home/m/Documents", term:"--notes" });
    assert.deepEqual(files.command(i, 5).slice(-4), ["--fixed-strings", "--", "--notes", "/home/m/Documents"]);
    assert.equal(files.request('"~/My Documents" notes', home, []).folder, "/home/m/My Documents");
    assert.equal(files.request("not an app", home, []), null);
    assert.deepEqual(files.request("notes", home, ["notes"]), { mode:"exact", folder:home, term:"notes" });
    assert.ok(files.exactFilename("/home/m/Notes.pdf", "notes"));
    assert.equal(files.exactFilename("/home/m/Notes old.pdf", "notes"), false);
});
test("only text that starts like a path browses, and going deeper extends what was typed", () => {
    const home = "/home/m";
    assert.deepEqual(files.browse("~/", home), { typed:"~/", folder:"/home/m/", filter:"" });
    assert.deepEqual(files.browse("~/My Documents/pl", home), { typed:"~/My Documents/", folder:"/home/m/My Documents/", filter:"pl" });
    assert.deepEqual(files.browse("/etc", home), { typed:"/", folder:"/", filter:"etc" });
    assert.equal(files.request("~/My Documents/pl", home, []), null);
    for (const text of ["", "~", "notes", "a/b", "file:///etc", "https://a.com/b", "/a\nb"])
        assert.equal(files.browse(text, home), null, text);
});
test("address intents only open valid HTTP(S) addresses; scopes and fallback preserve intent", () => {
    assert.equal(web.launchUrl(web.interpret("example.com")), "https://example.com");
    assert.equal(web.interpret("example.com", true).mode, "search");
    assert.equal(web.interpret("web firefox").query, "firefox");
    assert.equal(web.interpret("open missingapp").query, "open missingapp");
    assert.equal(web.interpret("~/Documents notes"), null);
    for (const invalid of ["javascript:alert(1)", "https://a.com@evil.com", "https://a.com:65536",
        "https://a.com/ with-space", "https://a.com\\b", "https://a.com/\n"]) {
        assert.equal(web.address(invalid), "", invalid);
    }
});
test("explicit scope never leaks; ambiguity comes before display limit and does not mutate prior rows", () => {
    const app = { id:"notes-app", source:"desktop", metadata:{ exactAppName:true } };
    const file = { id:"notes-file", source:"files", metadata:{ exactFileName:true } };

    assert.deepEqual(arbiter.choose([file], { active:true }), [file]);
    for (const rows of [[app,file], [file,app], [app]]) {
        const out = arbiter.choose(rows, { active:false }, rows.length === 1);
        assert.ok(out[0].metadata.explicitSelection);
        assert.equal(out[0].id, "notes-app");
    }
    assert.equal(app.metadata.explicitSelection, undefined);
});
