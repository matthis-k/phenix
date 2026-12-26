const assert = require("node:assert/strict");
const test = require("node:test");
const c = require("../providers/ProviderContract.js");
const open = { verb: "open", target: "atlas" };
const fixture = (...nodes) => ({
  provider: { version: 1, providerId: "example.projects", scope: "@project", nodes },
  enabled: true, handlers: { open: target => target === "atlas" }
});
const row = { id: "atlas", title: "Atlas", action: open };
const run = (r, q = "@project atlas", max = 12) => c.search(c.matchScope([r], [], q), 42, null, max);

test("explicit scope is whole-token and built-in scopes cannot be shadowed", () => {
  const r = fixture(row);
  assert.equal(c.matchScope([r], [], "atlas"), null);
  assert.equal(c.matchScope([r], [], "@project atlas", ["@project"]), null);
  assert.equal(c.matchScope([r], [], "@projects atlas"), null);
  assert.equal(c.matchScope([r], [{ helpPrefixes: ["@project"] }], "@project atlas"), null);
  assert.deepEqual(c.matchScope([r], [], "  @project atlas  ").request, {
    raw: "  @project atlas  ", text: "atlas", browse: true, tokens: ["atlas"]
  });
});
test("duplicate scopes, duplicate provider identity and wrong versions fail closed", () => {
  const r = fixture(row);
  const sameId = { ...r, provider: { ...r.provider, scope: "@another" } };
  for (const regs of [[r, r], [r, sameId], [{ ...r, provider: { ...r.provider, version: 2 } }]]) {
    assert.equal(c.matchScope(regs, [], "@project atlas").registration, null);
  }
});
test("disabled provider is not called", () => {
  const r = fixture(row);
  r.enabled = false;
  r.provider.search = () => { throw Error("not called"); };
  assert.equal(run(r).error, "provider-unavailable");
});
test("plain manifest derives label evidence; unknown words do not match", () => {
  const r = fixture(row);
  assert.equal(run(r).rows[0].title, "Atlas");
  assert.equal(run(r, "@project at").rows[0].metadata.explicitSelection, false);
  assert.deepEqual(run(r, "@project atlas nowhere").rows, []);
  assert.deepEqual(run(r, "@project atlas atlas").rows, []);
});
test("bounded typed evidence ignores arbitrary scores and requires token coverage", () => {
  const tokens = [{ token: 0, quality: "exact" }, { token: 0, quality: "exact", score: 999 }];
  assert.equal(c.evidenceOrder(tokens, 2), 0);
  assert.equal(c.evidenceOrder([{ token: 0, quality: "__proto__" }], 1), 0);
  assert.equal(c.evidenceOrder([{ token: 1, quality: "exact" }], 1), 0);
});
test("same-tier ties remain unselected even if second result is capped", () => {
  const r = fixture(row, { ...row, id: "second" });
  const result = run(r, "@project atlas", 1);
  assert.equal(result.rows.length, 1);
  assert.equal(result.rows[0].metadata.explicitSelection, true);
  assert.equal(c.dispatch(result, [r], "provider:@project:second", 42, "provider-action"), false);
});
test("bare scope does not choose; browse-only child is not dispatched until visible", () => {
  const r = fixture({ ...row, children: [{ id: "copy", title: "Copy", action: open, browseOnly: true }] });
  assert.equal(run(r, "@project").rows[0].metadata.explicitSelection, true);
  assert.equal(run(r).rows[0].children.length, 0);
  assert.equal(c.dispatch(run(r), [r], "provider:@project:copy", 42, "provider-action"), false);
  assert.equal(run(r, "@project atlas ").rows[0].children.length, 1);
});
test("headings do not activate and delegates only use declared child actions", () => {
  const child = { id: "sub", title: "Open", action: open };
  const heading = run(fixture({ ...row, kind: "heading", children: [child] })).rows[0];
  assert.equal(heading.selectable, false);
  assert.equal(heading.children[0].metadata.explicitSelection, true);
  assert.equal(run(fixture({ ...row, kind: "delegate", children: [child], defaultChild: "sub" })).rows[0].selectable, true);
  assert.equal(run(fixture({ ...row, kind: "delegate", children: [child], defaultChild: "absent" })).rows[0].selectable, false);
});
test("ungranted verbs, forged IDs and stale snapshots do not dispatch", () => {
  const r = fixture(row, { ...row, id: "bad", action: { verb: "toString", target: "atlas" } });
  const s = run(r);
  const id = s.rows[0].nodeId;
  assert.equal(c.dispatch(s, [r], id, 42, "provider-action"), true);
  assert.equal(c.dispatch(s, [r], id, 41, "provider-action"), false);
  assert.equal(c.dispatch(s, [r], id, 42, "other"), false);
  assert.equal(c.dispatch(s, [r], "provider:@project:bad", 42, "provider-action"), false);
  assert.equal(c.dispatch(s, [], id, 42, "provider-action"), false);
  r.handlers = {};
  assert.equal(c.dispatch(s, [r], id, 42, "provider-action"), false);
});
test("cycles and duplicate node identities do not recur; thrown providers are isolated", () => {
  const cyclic = { ...row, children: [] }; cyclic.children.push(cyclic);
  assert.equal(run(fixture(cyclic, row)).rows.length, 1);
  const bad = fixture(row); bad.provider.search = () => { throw Error("provider failed"); };
  assert.equal(run(bad).error, "provider-failed");
});
test("a data-only pack can append granted leaves at the declared owner slot only", () => {
  const r = fixture({ ...row, contributionPoint: "project.actions", contributionTarget: "atlas" });
  r.provider.contributionPoints = ["project.actions"];
  r.handlers["open-editor"] = target => target === "atlas";
  const pack = { id: "editor", owner: "example.projects", version: 1, point: "project.actions",
    actions: [{ id: "edit", title: "Open in Editor", verb: "open-editor", target: "forged" }] };
  r.contributions = [pack, { ...pack, id: "wrong-version", version: 2 },
    { ...pack, id: "wrong-owner", owner: "elsewhere" }, { ...pack, id: "wrong-slot", point: "other" }];
  const s = run(r);
  assert.deepEqual(s.rows[0].children.map(c => c.title), ["Open in Editor"]);
  assert.equal(c.dispatch(s, [r], s.rows[0].children[0].nodeId, 42, "provider-action"), true);
  assert.equal(c.dispatch(s, [r], s.rows[0].nodeId, 42, "provider-action"), true);
  r.contributions = [pack, pack];
  assert.deepEqual(run(r).rows[0].children, []);
});
test("an external example speaks the same data contract", () => {
  const { spawnSync } = require("node:child_process");
  const path = require("node:path");
  const worker = path.join(__dirname, "../providers/examples/projects-worker.cjs");
  const reply = spawnSync(process.execPath, [worker, JSON.stringify({
    version: 1, query: "atlas", browse: false
  })], { encoding: "utf8", timeout: 5000 });
  assert.equal(reply.status, 0, reply.stderr);
  const response = JSON.parse(reply.stdout);
  assert.equal(response.version, 1);
  const r = fixture();
  const result = c.search(c.matchScope([r], [], "@project atlas"), 2, response, 3);
  assert.equal(result.rows[0].title, "Atlas");
  assert.equal(c.dispatch(result, [r], result.rows[0].nodeId, 2, "provider-action"), true);
});
test("unmatched catalog entries do not spend the tree budget; truncation removes the default", () => {
  const unrelated = Array.from({ length: 180 }, (_, i) => ({ id: "n" + i, title: "Unrelated" }));
  assert.equal(run(fixture(...unrelated, row)).rows[0].metadata.explicitSelection, false);
  const lots = Array.from({ length: 160 }, (_, i) => ({ ...row, id: "x" + i, title: "Atlas " + i }));
  const limited = run(fixture(...lots), "@project atlas", 1);
  assert.equal(limited.incomplete, true);
  assert.equal(limited.rows[0].metadata.explicitSelection, true);
  const prefixes = unrelated.map(entry => ({ ...entry, title: "AtlasLike" }));
  assert.equal(run(fixture(...prefixes, row)).rows[0].title, "Atlas");
});
test("alternate actions preserve the configured default and never invent a fallback", () => {
  const withActions = { ...row, actions: [
    { ...open, id: "secondary", target: "wrong-target" },
    { ...open, id: "primary" },
    { ...open, id: "duplicate" },
    { ...open, id: "duplicate" }
  ], defaultAction: "primary" };
  const r = fixture(withActions);
  const s = run(r), result = s.rows[0];
  assert.deepEqual(result.actions.map(a => [a.id, a.default]), [["secondary", false], ["primary", true]]);
  assert.ok(c.dispatch(s, [r], result.nodeId, 42, "primary"));
  assert.equal(c.dispatch(s, [r], result.nodeId, 42, "secondary"), false);
  assert.equal(c.dispatch(s, [r], result.nodeId, 42, "duplicate"), false);
  const noDefault = run(fixture({ ...withActions, defaultAction: "missing" })).rows[0];
  assert.equal(noDefault.metadata.explicitSelection, true);
  assert.deepEqual(noDefault.recipes.activate, [["noop"]]);
});
