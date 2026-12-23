import importlib.util
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

source = Path(__file__).parents[1] / "tools/phenix-change.py"
spec = importlib.util.spec_from_file_location("phenix_change", source)
pc = importlib.util.module_from_spec(spec)
sys.modules["phenix_change"] = pc
spec.loader.exec_module(pc)

A, B, C, D = (c * 40 for c in "abcd")


def git(path, *args):
    return subprocess.run(["git", "-c", "user.name=t", "-c", "user.email=t@t", *args], cwd=path, check=True,
                          capture_output=True, text=True).stdout.strip()


def pin_patch(old, new, extra=""):
    return f'@@ -1 +1 @@\n-        "rev": "{old}",\n+        "rev": "{new}",{extra}'


class FakeGitHub:
    """Answers from dictionaries and records what the tool tried to change."""

    def __init__(self):
        self.owner = "me"
        self.pulls, self.gates, self.commits, self.files, self.compare, self.writes = {}, {}, {}, {}, {}, []

    def pull(self, repo, number, sha, **fields):
        self.pulls[(repo, number)] = {
            "number": number, "state": "open", "draft": False, "merged_at": None, "merge_commit_sha": None,
            "mergeable": True, "created_at": f"2026-01-{number:02}", "body": "", "base": {"ref": "dev"},
            "head": {"sha": sha, "ref": f"feat/x{number}", "repo": {"full_name": f"me/{repo}"}}, **fields}
        self.gates.setdefault(sha, "success")

    def __call__(self, path, method="GET", **fields):
        repo, _, rest = path.partition("/")
        parts = rest.split("?")[0].split("/")
        if method != "GET":
            self.writes.append((method, path, fields))
            if rest.endswith("/merge"):
                pr = self.pulls[(repo, int(parts[1]))]
                assert fields["sha"] == pr["head"]["sha"]
                pr.update(merged_at="now", merge_commit_sha=D)
                return {"sha": D}
            return {}
        if parts[0] == "pulls":
            return self.pulls[(repo, int(parts[1]))]
        if parts[0] == "commits":
            return self.commits[parts[1]]
        if parts[0] == "compare":
            return {"status": "behind", "behind_by": 0, **self.compare.get(parts[1].split("...")[1], {})}
        raise AssertionError(path)

    def pages(self, path, key=None):
        repo, _, rest = path.partition("/")
        parts = rest.split("?")[0].split("/")
        if key == "check_runs":
            state = self.gates.get(parts[1])
            return [] if state is None else [{"id": 1, "name": "gate", "status": "completed", "conclusion": state}]
        if parts == ["pulls"]:
            return [p for (r, _), p in sorted(self.pulls.items()) if r == repo and p["state"] == "open"]
        return self.files.get((repo, int(parts[1]), parts[2]), [])


def item(*pulls):
    return {"branch": "feat/x", "pulls": [{"repo": r, "number": n, "head": h, "depends": []} for r, n, h in pulls]}


class Queue(unittest.TestCase):
    def setUp(self):
        self.gh = FakeGitHub()
        self.ws = pc.Workspace(Path("/nowhere"), self.gh, list(pc.ORDER))

    def step(self, *pulls, dry_run=False):
        with mock.patch("builtins.print"):
            return pc.step(self.ws, item(*pulls), dry_run)

    def test_merges_exactly_the_approved_commit(self):
        self.gh.pull("phenix-de", 1, A)
        self.assertEqual(self.step(("phenix-de", 1, A))[0], "merged")
        self.assertEqual(self.gh.writes, [("PUT", "phenix-de/pulls/1/merge", {"merge_method": "squash", "sha": A})])

    def test_a_changed_pull_request_needs_a_new_review(self):
        self.gh.pull("phenix-de", 1, B)
        self.gh.commits[B] = {"parents": [{"sha": A}], "files": [{"filename": "src/a.rs", "status": "modified", "patch": pin_patch(C, D)}]}
        state, why = self.step(("phenix-de", 1, A))
        self.assertEqual(state, "dropped")
        self.assertIn("changed after you approved", why)
        self.assertEqual(self.gh.writes, [])

    def test_approval_survives_a_pin_move_and_nothing_else_on_the_line(self):
        self.gh.pull("phenix-de", 1, B)
        change = {"filename": "flake.lock", "status": "modified", "patch": pin_patch(C, D)}
        self.gh.commits[B] = {"parents": [{"sha": A}], "files": [change]}
        self.assertEqual(self.step(("phenix-de", 1, A), dry_run=True), ("waiting", "phenix-de#1 would merge now"))
        change["patch"] = pin_patch(C, D, ' "url": "elsewhere"')
        self.assertEqual(self.step(("phenix-de", 1, A))[0], "dropped")

    def test_approval_survives_only_githubs_own_merge_of_dev(self):
        self.gh.pull("phenix-de", 1, B)
        merge = {"parents": [{"sha": A}, {"sha": C}], "committer": {"login": "web-flow"}, "commit": {"verification": {"verified": True}}}
        self.gh.commits[B] = merge
        self.assertEqual(self.step(("phenix-de", 1, A), dry_run=True)[0], "waiting")
        for broken in ({"committer": {"login": "someone"}}, {"commit": {"verification": {"verified": False}}}):
            self.gh.commits[B] = {**merge, **broken}
            self.assertEqual(self.step(("phenix-de", 1, A))[0], "dropped")
        self.gh.commits[B] = merge
        self.gh.compare[C] = {"status": "ahead"}  # merged something that is not on dev
        self.assertEqual(self.step(("phenix-de", 1, A))[0], "dropped")

    def test_an_outdated_branch_is_updated_and_waits(self):
        self.gh.pull("phenix-de", 1, A)
        self.gh.compare[A] = {"behind_by": 2}
        self.assertEqual(self.step(("phenix-de", 1, A))[0], "waiting")
        self.assertEqual(self.gh.writes, [("PUT", "phenix-de/pulls/1/update-branch", {"expected_head_sha": A})])

    def test_gate_conflict_and_closing_drop_a_change(self):
        for state, fields in (("failure", {}), ("success", {"mergeable": False}), ("success", {"state": "closed"}), ("success", {"draft": True})):
            self.gh.pull("phenix-de", 1, A, **fields)
            self.gh.gates[A] = state
            self.assertEqual(self.step(("phenix-de", 1, A))[0], "dropped")
        self.gh.pull("phenix-de", 1, A)
        self.gh.gates[A] = None
        self.assertEqual(self.step(("phenix-de", 1, A)), ("waiting", "phenix-de#1 waits for its gate"))
        self.assertEqual(self.gh.writes, [])

    def test_providers_merge_first_and_consumers_repin_the_landed_commit(self):
        self.gh.pull("phenix-canvas", 2, B)
        self.gh.pull("phenix-qt-lib", 1, A)
        self.gh.files[("phenix-qt-lib", 1, "commits")] = [{"sha": A}]
        self.gh.files[("phenix-canvas", 2, "files")] = [{"filename": "flake.lock", "patch": pin_patch(C, A)}]
        state, why = self.step(("phenix-canvas", 2, B), ("phenix-qt-lib", 1, A))
        self.assertEqual(state, "waiting")
        self.assertIn("must pin the merged phenix-qt-lib dddddddddddd", why)
        self.assertEqual([w[1] for w in self.gh.writes], ["phenix-qt-lib/pulls/1/merge"])
        self.gh.files[("phenix-canvas", 2, "files")][0]["patch"] = pin_patch(C, D)
        self.assertEqual(self.step(("phenix-canvas", 2, B), ("phenix-qt-lib", 1, A))[0], "merged")

    def test_one_failure_does_not_stop_the_others(self):
        with tempfile.TemporaryDirectory() as tmp:
            self.ws.root = Path(tmp)
            self.gh.pull("phenix-de", 1, A)
            self.gh.gates[A] = "failure"
            self.gh.pull("phenix-canvas", 2, B)
            self.ws.state("approved.json").write_text(json.dumps([item(("phenix-de", 1, A)), item(("phenix-canvas", 2, B))]))
            with mock.patch("builtins.print"):
                self.assertEqual(pc.queue(self.ws, False, False), 1)
            self.assertEqual([w[1] for w in self.gh.writes], ["phenix-canvas/pulls/2/merge"])
            self.assertEqual(pc.load(self.ws.state("approved.json")), [])


def change(branch, *pulls):
    return pc.Change(branch, [pc.Pull(repo, n, A, list(files), "r", "c", "", list(depends)) for repo, n, files, depends in pulls], branch)


class Review(unittest.TestCase):
    def names(self, *candidates):
        together, separately, later = pc.select(list(candidates))
        return [c.branch for c in together], [c.branch for c in separately], [(c.branch, why) for c, why in later]

    def test_overlapping_and_dependent_changes_wait(self):
        got = self.names(
            change("a", ("phenix-de", 1, ["x.qml", "flake.lock"], [])),
            change("b", ("phenix-de", 2, ["x.qml"], [])),
            change("c", ("phenix-de", 3, ["y.qml", "flake.lock"], [])),
            change("d", ("phenix-canvas", 4, ["x.qml"], ["phenix-de#3"])))
        self.assertEqual(got[0], ["a", "c"])
        self.assertEqual(got[2], [("b", "after a, which edits the same files"), ("d", "after phenix-de#3")])

    def test_sensitive_changes_are_never_in_the_bulk_list(self):
        for path in (".github/workflows/ci.yml", "lib/promote.py", "packages/phenix-credentials/src/lib.rs", "secrets/host.yaml",
                     "rulesets/lifecycle.json", "crates/x/src/migration_v2.rs"):
            self.assertEqual(self.names(change("a", ("phenix-ai", 1, [path], [])))[1], ["a"], path)
        self.assertEqual(self.names(change("a", ("phenix-ai", 1, ["src/promoted.rs", "docs/a.md"], [])))[0], [])
        self.assertEqual(self.names(change("a", ("phenix-ai", 1, ["src/lib.rs"], [])))[0], ["a"])

    def test_list_is_short(self):
        got = self.names(*(change(f"c{i}", ("phenix-de", i, [f"{i}.qml"], [])) for i in range(9)))
        self.assertEqual((len(got[0]), got[2][0][1]), (pc.LIMIT, "next list"))

    def test_only_complete_green_changes_are_ready(self):
        gh = FakeGitHub()
        block = "Text\n\n```phenix-review\nresult: Works\nchecked: Ran it: twice\n```\n"
        same = {"ref": "feat/pair", "repo": {"full_name": "me/phenix-de"}}
        gh.pull("phenix-de", 1, A, body=block)
        gh.pull("phenix-de", 2, B, body="no block")
        gh.pull("phenix-de", 3, C, body=block, head={"sha": C, **same})
        gh.pull("phenix-canvas", 4, D, body=block, draft=True, head={"sha": D, "ref": "feat/pair", "repo": {"full_name": "me/phenix-canvas"}})
        gh.pull("phenix-de", 5, A, body=block, head={"sha": A, "ref": "feat/fork", "repo": {"full_name": "other/phenix-de"}})
        finished, waiting = pc.ready(pc.Workspace(Path("/"), gh, ["phenix-de", "phenix-canvas"]))
        self.assertEqual([(c.branch, c.pulls[0].checked) for c in finished], [("feat/x1", "Ran it: twice")])
        self.assertIn("phenix-de#3: waits for phenix-canvas#4", waiting)
        self.assertIn("phenix-de#5: from a fork", waiting)

    def test_approval_records_what_was_listed(self):
        with tempfile.TemporaryDirectory() as tmp:
            ws = pc.Workspace(Path(tmp), FakeGitHub(), [])
            ws.state("review.json").write_text(json.dumps([item(("phenix-de", 1, A)), {**item(("phenix-de", 2, B)), "branch": "feat/y"}]))
            with mock.patch("builtins.print"):
                pc.approve(ws, [2])
            self.assertEqual([i["pulls"][0]["head"] for i in pc.load(ws.state("approved.json"))], [B])
            for wrong in (0, 3):
                with self.assertRaises(pc.Problem):
                    pc.approve(ws, [wrong])


class Worktrees(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        base = Path(self.tmp.name)
        self.root = base / "root"
        for name, path in (("phenix", self.root), ("phenix-de", self.root / "repos/phenix-de"), ("phenix-canvas", self.root / "repos/phenix-canvas")):
            origin = base / f"{name}.git"
            subprocess.run(["git", "init", "-q", "--bare", "-b", "dev", str(origin)], check=True)
            subprocess.run(["git", "clone", "-q", str(origin), str(path)], check=True, capture_output=True)
            (path / "flake.nix").write_text("{}")
            if name == "phenix":
                (path / ".phenix-workspace.json").write_text('{"owner": "me"}')
                (path / ".gitignore").write_text("/repos/\n/changes/\n/.phenix-workspace/\n")
                node = lambda repo: {"locked": {"owner": "me", "repo": repo}}
                (path / "flake.lock").write_text(json.dumps({"root": "root", "nodes": {
                    "root": {"inputs": {"phenix-de": "de", "canvas": "cv"}}, "de": node("phenix-de"), "cv": node("phenix-canvas")}}))
            git(path, "checkout", "-q", "-B", "dev"); git(path, "add", "-A"); git(path, "commit", "-qm", "start"); git(path, "push", "-q", "origin", "dev")
        self.ws = pc.Workspace.find(str(self.root))
        self.ws.gh = FakeGitHub()
        quiet = mock.patch("builtins.print"); quiet.start(); self.addCleanup(quiet.stop)

    def test_start_nix_and_finish(self):
        pc.start(self.ws, "feat/edge", ["phenix-canvas", "phenix-de"])
        pc.start(self.ws, "feat/edge", ["phenix-de"])  # repeating is harmless
        pc.start(self.ws, "fix/other", ["phenix-de"])  # and so is a second change in the same repository
        self.assertEqual([r for r, _ in pc.changes(self.ws)["feat/edge"]], ["phenix-de", "phenix-canvas"])
        self.assertEqual(git(self.root / "repos/phenix-de", "status", "--porcelain"), "")
        self.assertEqual(git(self.root, "status", "--porcelain"), "")
        change = self.root / "changes/feat-edge"
        self.assertEqual(pc.nix(self.ws, "feat/edge", ["flake", "check", "-L"]), [
            "nix", "flake", "check", "--override-input", "phenix-de", f"git+file://{change}/phenix-de",
            "--override-input", "canvas", f"git+file://{change}/phenix-canvas", "--no-write-lock-file", "-L"])
        (change / "phenix-de/new").write_text("x")
        with self.assertRaisesRegex(pc.Problem, "phenix-de: uncommitted edits"):
            self.finish("feat/edge")
        self.assertTrue((change / "phenix-canvas").exists())
        git(change / "phenix-de", "add", "-A"); git(change / "phenix-de", "commit", "-qm", "work")
        with self.assertRaisesRegex(pc.Problem, "phenix-de: not merged"):
            self.finish("feat/edge")
        head = git(change / "phenix-de", "rev-parse", "HEAD")
        git(change / "phenix-de", "push", "-q", "origin", "HEAD:refs/pull/7/head")
        merged = {"number": 7, "merged_at": "now", "head": {"sha": head}}
        self.finish("feat/edge", merged)
        self.assertFalse(change.exists())
        self.assertEqual(list(pc.changes(self.ws)), ["fix/other"])

    def finish(self, branch, pr=None):
        with mock.patch.object(pc, "pull", return_value=pr):
            pc.finish(self.ws, branch)

    def test_finish_keeps_commits_that_were_not_part_of_the_merge(self):
        pc.start(self.ws, "feat/edge", ["phenix-de"])
        path = self.root / "changes/feat-edge/phenix-de"
        (path / "a").write_text("x"); git(path, "add", "-A"); git(path, "commit", "-qm", "merged"); git(path, "push", "-q", "origin", "HEAD:refs/pull/7/head")
        (path / "b").write_text("x"); git(path, "add", "-A"); git(path, "commit", "-qm", "later")
        with self.assertRaisesRegex(pc.Problem, "commits that the merged PR does not"):
            self.finish("feat/edge", {"number": 7, "merged_at": "now", "head": {"sha": "x"}})
        self.assertTrue(path.exists())

    def test_a_worktree_of_the_root_is_not_the_workspace(self):
        pc.start(self.ws, "docs/guide", ["phenix"])
        inside = self.root / "changes/docs-guide/phenix"
        with mock.patch.object(pc.Path, "resolve", lambda path: inside if str(path) == "." else path):
            self.assertEqual(pc.Workspace.find(None).root, self.root)

    def test_names_are_checked(self):
        for branch, repos in (("edge", ["phenix-de"]), ("feat/../x", ["phenix-de"]), ("feat/x", ["other"])):
            with self.assertRaises(pc.Problem):
                pc.start(self.ws, branch, repos)


if __name__ == "__main__":
    unittest.main()
