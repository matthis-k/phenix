#!/usr/bin/env python3
"""Work on changes that span Phenix repositories, and merge the approved ones.

  change   one branch name and one worktree per affected repository
  review   a short list of finished, non-overlapping changes to decide on
  queue    merges exactly the approved commits, providers first

GitHub holds all shared state: branches, pull requests, checks. The only local
state is the numbered list and the approvals under .phenix-workspace/.
See docs/workflow/changes.md.
"""
from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
import time
from dataclasses import dataclass, field
from pathlib import Path

BASE = "dev"
LIMIT = 7
BRANCH = re.compile(r"^(feat|fix|perf|refactor|test|docs|ci|chore)/[a-z0-9][a-z0-9.-]*$")
# Providers before consumers; docs/lifecycle.md in phenix-flake-ci.
ORDER = ["phenix-flake-ci", "phenix-pins", "phenix-plugins", "phenix-qt-lib", "phenix-ai", "phenix-de",
         "phenix-canvas", "phenix-ai.nvim", "phenix-nvim", "phenix-hosts", "phenix"]
# Changes here decide who may do what. They get a question of their own.
SENSITIVE = re.compile(
    r"(^|/)(\.github/workflows|rulesets)/|(^|/)[^/]*(secret|credential|migration|promote)[^/]*(/|$)|\.sops\."
    r"|(^|/)pin-exceptions\.json$", re.IGNORECASE)
PIN_FILES = {"flake.nix", "flake.lock", "Cargo.toml", "Cargo.lock", "CMakeLists.txt"}
PIN = re.compile(r'[0-9a-f]{40}|(?<="narHash": ")sha256-[A-Za-z0-9+/=]+|(?<="lastModified": )\d+')


class Problem(Exception):
    """Shown to the user without a traceback."""


def run(*cmd: str, cwd: Path | None = None, check: bool = True) -> str:
    result = subprocess.run(cmd, cwd=cwd, capture_output=True, text=True)
    if check and result.returncode:
        raise Problem(f"{' '.join(cmd[:4])}: {(result.stderr or result.stdout).strip()}")
    return result.stdout.strip()


class GitHub:
    def __init__(self, owner: str):
        self.owner = owner

    def __call__(self, path: str, method: str = "GET", **fields):
        cmd = ["gh", "api", "-X", method, f"repos/{self.owner}/{path}"]
        for key, value in fields.items():
            cmd += ["-f", f"{key}={value}"]
        return json.loads(run(*cmd) or "null")

    def pages(self, path: str, key: str | None = None) -> list:
        out = []
        for page in range(1, 11):
            data = self(f"{path}{'&' if '?' in path else '?'}per_page=100&page={page}")
            items = data[key] if key else data
            out += items
            if len(items) < 100:
                return out
        raise Problem(f"{path}: more than 1000 results")


@dataclass
class Workspace:
    root: Path
    gh: GitHub
    repositories: list[str]

    @classmethod
    def find(cls, root: str | None) -> "Workspace":
        start = Path(root or ".").resolve()
        found = [path for path in (start, *start.parents) if (path / ".phenix-workspace.json").is_file()]
        if not found:
            raise Problem("cannot find a Phenix workspace root; pass --root PATH")
        # The outermost: a change may contain a worktree of the root itself.
        path = start if root else found[-1]
        policy = json.loads((path / ".phenix-workspace.json").read_text())
        lock = json.loads((path / "flake.lock").read_text())
        names = {(node.get("locked") or {}).get("repo") for node in lock["nodes"].values()
                 if (node.get("locked") or {}).get("owner", "").lower() == policy["owner"].lower()}
        return cls(path, GitHub(policy["owner"]), [name for name in ORDER if name in names or name == "phenix"])

    def clone(self, repo: str) -> Path:
        """The clone worktrees branch from. The root is its own clone."""
        path = self.root if repo == "phenix" else self.root / "repos" / repo
        if not (path / ".git").exists():
            raise Problem(f"{repo} is not cloned; run `nix run .#init-workspace`")
        return path

    def change_dir(self, branch: str) -> Path:
        return self.root / "changes" / branch.replace("/", "-")

    def state(self, name: str) -> Path:
        path = self.root / ".phenix-workspace" / name
        path.parent.mkdir(exist_ok=True)
        return path


# --------------------------------------------------------------------- change


def check_branch(branch: str) -> str:
    if not BRANCH.match(branch):
        raise Problem(f"`{branch}` is not a topic branch; use for example feat/edge-handle")
    return branch


def start(ws: Workspace, branch: str, repos: list[str]) -> None:
    check_branch(branch)
    unknown = [repo for repo in repos if repo not in ws.repositories]
    if unknown:
        raise Problem(f"unknown repositories: {', '.join(unknown)}; known: {', '.join(ws.repositories)}")
    for repo in sorted(set(repos), key=ORDER.index):
        clone, path = ws.clone(repo), ws.change_dir(branch) / repo
        if path.exists():
            print(f"{repo}: already in {path.relative_to(ws.root)}")
            continue
        run("git", "fetch", "--quiet", "origin", cwd=clone)
        if run("git", "ls-remote", "--heads", "origin", branch, cwd=clone):
            # Someone else's branch, or this change on another machine.
            run("git", "worktree", "add", "--quiet", "--track", "-b", branch, str(path), f"origin/{branch}", cwd=clone)
            print(f"{repo}: continued origin/{branch} in {path.relative_to(ws.root)}")
        else:
            run("git", "worktree", "add", "--quiet", "--no-track", "-b", branch, str(path), f"origin/{BASE}", cwd=clone)
            print(f"{repo}: started from origin/{BASE} in {path.relative_to(ws.root)}")


def changes(ws: Workspace) -> dict[str, list[tuple[str, Path]]]:
    found: dict[str, list[tuple[str, Path]]] = {}
    for path in sorted((ws.root / "changes").glob("*/*")):
        if path.name in ORDER and (path / ".git").exists():
            branch = run("git", "branch", "--show-current", cwd=path)
            found.setdefault(branch or "(detached)", []).append((path.name, path))
    return {branch: sorted(items, key=lambda i: ORDER.index(i[0])) for branch, items in sorted(found.items())}


def gate(gh: GitHub, repo: str, sha: str) -> str:
    """success, failure or pending, from the newest run of the required check."""
    runs = [c for c in gh.pages(f"{repo}/commits/{sha}/check-runs", "check_runs") if c["name"] == "gate"]
    if not runs:
        return "pending"
    newest = max(runs, key=lambda c: c["id"])
    if newest["status"] != "completed":
        return "pending"
    return "success" if newest["conclusion"] == "success" else "failure"


def pull(gh: GitHub, repo: str, branch: str) -> dict | None:
    found = gh(f"{repo}/pulls?state=all&head={gh.owner}:{branch}&per_page=1")
    return found[0] if found else None


def status(ws: Workspace, branch: str | None, offline: bool) -> None:
    listed = changes(ws)
    if branch:
        listed = {branch: listed.get(branch) or []}
    if not any(listed.values()):
        print("no changes in progress" if not branch else f"no worktrees for {branch}")
        return
    for name, items in listed.items():
        print(name)
        for repo, path in items:
            behind, ahead = run("git", "rev-list", "--left-right", "--count", f"origin/{BASE}...HEAD", cwd=path).split()
            notes = [f"{ahead} ahead, {behind} behind {BASE}"]
            if run("git", "status", "--porcelain", cwd=path):
                notes.append("uncommitted edits")
            if not offline:
                pr = pull(ws.gh, repo, name)
                if pr is None:
                    notes.append("no PR")
                else:
                    state = "merged" if pr["merged_at"] else "draft" if pr["draft"] else pr["state"]
                    notes.append(f"PR #{pr['number']} {state}")
                    if state in ("open", "draft"):
                        notes.append(f"gate {gate(ws.gh, repo, pr['head']['sha'])}")
                    if pr["head"]["sha"] != run("git", "rev-parse", "HEAD", cwd=path) and state != "merged":
                        notes.append("local and pushed commits differ")
            print(f"  {repo:16} {'; '.join(notes)}")


def nix(ws: Workspace, branch: str, args: list[str]) -> list[str]:
    """Nix against the root lock with only this change's repositories replaced."""
    items = changes(ws).get(branch)
    if not items:
        raise Problem(f"no worktrees for {branch}")
    if not args:
        raise Problem("name a Nix command, for example: change nix feat/x -- build .#phenix-canvas")
    words = 2 if args[0] == "flake" else 1
    names = {node_repo(ws, name): name for name in root_inputs(ws)}
    overrides = [part for repo, path in items if repo != "phenix"
                 for part in ("--override-input", names[repo], f"git+file://{path}")]
    return ["nix", *args[:words], *overrides, "--no-write-lock-file", *args[words:]]


def root_inputs(ws: Workspace) -> dict:
    lock = json.loads((ws.root / "flake.lock").read_text())
    return {k: v for k, v in lock["nodes"][lock["root"]]["inputs"].items() if isinstance(v, str)}


def node_repo(ws: Workspace, name: str) -> str | None:
    lock = json.loads((ws.root / "flake.lock").read_text())
    return (lock["nodes"][root_inputs(ws)[name]].get("locked") or {}).get("repo")


def finish(ws: Workspace, branch: str) -> None:
    items = changes(ws).get(branch)
    if not items:
        raise Problem(f"no worktrees for {branch}")
    blocked = []
    for repo, path in items:
        pr = pull(ws.gh, repo, branch)
        if run("git", "status", "--porcelain", cwd=path):
            blocked.append(f"{repo}: uncommitted edits")
        elif run("git", "rev-list", "--count", f"origin/{BASE}..HEAD", cwd=path) == "0":
            continue  # nothing was committed here
        elif not pr or not pr["merged_at"]:
            blocked.append(f"{repo}: not merged")
        else:
            run("git", "fetch", "--quiet", "origin", f"refs/pull/{pr['number']}/head", cwd=path)
            if subprocess.run(["git", "merge-base", "--is-ancestor", "HEAD", "FETCH_HEAD"], cwd=path).returncode:
                blocked.append(f"{repo}: has commits that the merged PR does not")
    if blocked:
        raise Problem("kept everything:\n  " + "\n  ".join(blocked))
    for repo, path in items:
        run("git", "worktree", "remove", str(path), cwd=ws.clone(repo))
        run("git", "branch", "-D", branch, cwd=ws.clone(repo))
        print(f"{repo}: removed")
    ws.change_dir(branch).rmdir()


# --------------------------------------------------------------------- review


@dataclass
class Pull:
    repo: str
    number: int
    head: str
    files: list[str]
    result: str = ""
    checked: str = ""
    needs: str = ""
    depends: list[str] = field(default_factory=list)

    @property
    def id(self) -> str:
        return f"{self.repo}#{self.number}"


@dataclass
class Change:
    branch: str
    pulls: list[Pull]
    created: str

    @property
    def files(self) -> set[tuple[str, str]]:
        # Every change may relock; the queue brings it up to date before merging.
        return {(p.repo, f) for p in self.pulls for f in p.files if Path(f).name not in ("flake.lock", "Cargo.lock")}

    @property
    def sensitive(self) -> list[str]:
        return sorted({f for p in self.pulls for f in p.files if SENSITIVE.search(f)})


def review_block(body: str | None) -> dict[str, str]:
    """The `phenix-review` block of a pull request description."""
    match = re.search(r"^```phenix-review\r?\n(.*?)^```", body or "", re.MULTILINE | re.DOTALL)
    fields: dict[str, str] = {}
    for line in (match[1].splitlines() if match else []):
        key, _, value = line.partition(":")
        if key.strip() in ("result", "checked", "needs", "depends"):
            fields[key.strip()] = value.strip()
    return fields


def ready(ws: Workspace) -> tuple[list[Change], list[str]]:
    """Finished changes, and why the other open pull requests are not."""
    grouped: dict[str, list[Pull]] = {}
    created: dict[str, str] = {}
    unready: dict[str, list[str]] = {}
    for repo in ws.repositories:
        for pr in ws.gh.pages(f"{repo}/pulls?state=open&base={BASE}"):
            branch, name = pr["head"]["ref"], f"{repo}#{pr['number']}"
            created[branch] = min(created.get(branch, "9"), pr["created_at"])
            block = review_block(pr["body"])
            reason = ("draft" if pr["draft"]
                      else "from a fork" if (pr["head"]["repo"] or {}).get("full_name", "").lower() != f"{ws.gh.owner}/{repo}".lower()
                      else "no phenix-review block with result and checked" if not (block.get("result") and block.get("checked"))
                      else None)
            if reason is None and (state := gate(ws.gh, repo, pr["head"]["sha"])) != "success":
                reason = f"gate {state}"
            if reason:
                unready.setdefault(branch, []).append(f"{name}: {reason}")
                continue
            files = [f["filename"] for f in ws.gh.pages(f"{repo}/pulls/{pr['number']}/files")]
            grouped.setdefault(branch, []).append(Pull(
                repo, pr["number"], pr["head"]["sha"], files, block["result"], block["checked"], block.get("needs", ""),
                re.findall(r"[\w.-]+#\d+", block.get("depends", ""))))
    waiting = [reason for reasons in unready.values() for reason in reasons]
    finished = []
    for branch, pulls in grouped.items():
        if branch in unready:  # the same change is unfinished in another repository
            waiting += [f"{p.id}: waits for {unready[branch][0].split(':')[0]}" for p in pulls]
        else:
            finished.append(Change(branch, sorted(pulls, key=lambda p: ORDER.index(p.repo)), created[branch]))
    return sorted(finished, key=lambda c: c.created), waiting


def select(candidates: list[Change], limit: int = LIMIT) -> tuple[list[Change], list[Change], list[tuple[Change, str]]]:
    """(together, separately, later). `together` can merge in any order."""
    together: list[Change] = []
    separately: list[Change] = []
    later: list[tuple[Change, str]] = []
    open_ids = {p.id: c for c in candidates for p in c.pulls}
    for change in candidates:
        needed = [d for p in change.pulls for d in p.depends if d in open_ids and open_ids[d] is not change]
        overlap = next((other for other in together if other.files & change.files), None)
        if needed:
            later.append((change, f"after {', '.join(needed)}"))
        elif change.sensitive:
            separately.append(change)
        elif overlap:
            later.append((change, f"after {overlap.branch}, which edits the same files"))
        elif len(together) == limit:
            later.append((change, "next list"))
        else:
            together.append(change)
    return together, separately, later


def describe(number: int, change: Change) -> str:
    first = change.pulls[0]
    lines = [f"{number}. {' + '.join(p.repo for p in change.pulls)}: {first.result}",
             f"   Checked: {'; '.join(dict.fromkeys(p.checked for p in change.pulls))}"]
    needs = "; ".join(p.needs for p in change.pulls if p.needs)
    if needs:
        lines.append(f"   Needs you: {needs}")
    if change.sensitive:
        lines.append(f"   Sensitive: {', '.join(change.sensitive[:4])}")
    lines.append(f"   {' '.join(p.id for p in change.pulls)}")
    return "\n".join(lines)


def review(ws: Workspace) -> None:
    candidates, waiting = ready(ws)
    together, separately, later = select(candidates)
    numbered = together + separately
    for title, items in (("Ready, independent of each other", together), ("Decide one at a time", separately)):
        if items:
            print(f"{title}\n")
            for change in items:
                print(describe(numbered.index(change) + 1, change) + "\n")
    if not numbered:
        print("Nothing is ready for review.\n")
    for change, reason in later:
        print(f"Later: {change.branch} ({reason})")
    if waiting:
        print(f"Not ready: {len(waiting)} pull requests (`review --all` lists them)" if "--all" not in sys.argv
              else "Not ready:\n  " + "\n  ".join(waiting))
    ws.state("review.json").write_text(json.dumps([
        {"branch": c.branch, "result": c.pulls[0].result,
         "pulls": [{"repo": p.repo, "number": p.number, "head": p.head, "depends": p.depends} for p in c.pulls]}
        for c in numbered], indent=2) + "\n")


def load(path: Path) -> list[dict]:
    return json.loads(path.read_text()) if path.exists() else []


def approve(ws: Workspace, numbers: list[int]) -> None:
    listed = load(ws.state("review.json"))
    if any(not 1 <= n <= len(listed) for n in numbers):
        raise Problem(f"the last review listed 1 to {len(listed)}; run `review` again")
    approved = {item["branch"]: item for item in load(ws.state("approved.json"))}
    for n in numbers:
        item = listed[n - 1]
        approved[item["branch"]] = item
        print(f"approved {item['branch']}: " + ", ".join(f"{p['repo']}#{p['number']} at {p['head'][:8]}" for p in item["pulls"]))
    ws.state("approved.json").write_text(json.dumps(list(approved.values()), indent=2) + "\n")


# --------------------------------------------------------------------- queue


def only_pins(files: list[dict]) -> bool:
    """The files hold pins, and nothing but revisions and their hashes changed."""
    for item in files:
        if Path(item["filename"]).name not in PIN_FILES or item["status"] != "modified" or "patch" not in item:
            return False
        lines = item["patch"].splitlines()
        removed, added = ([PIN.sub("<pin>", line[1:]) for line in lines if line.startswith(sign)] for sign in "-+")
        if not removed or removed != added:
            return False
    return bool(files)


def carries(gh: GitHub, repo: str, approved: str, head: str) -> bool:
    """Whether an approval of one commit still covers a later head.

    It does across GitHub's own merges of dev and commits that only move pins.
    """
    for _ in range(20):
        if head == approved:
            return True
        commit = gh(f"{repo}/commits/{head}")
        parents = [p["sha"] for p in commit["parents"]]
        if len(parents) == 2:
            by_github = (commit.get("committer") or {}).get("login") == "web-flow" and commit["commit"]["verification"]["verified"]
            if not by_github or gh(f"{repo}/compare/{BASE}...{parents[1]}")["status"] not in ("behind", "identical"):
                return False
        elif len(parents) != 1 or not only_pins(commit.get("files") or []):
            return False
        head = parents[0]
    return False


def outdated_pin(gh: GitHub, repo: str, number: int, providers: list[dict]) -> str | None:
    """A pin on a topic commit of a provider that this change already merged.

    The squash replaced those commits, so nothing on dev contains them.
    """
    if not providers:
        return None
    added = "\n".join(line for f in gh.pages(f"{repo}/pulls/{number}/files")
                      for line in (f.get("patch") or "").splitlines() if line.startswith("+"))
    for provider in providers:
        for commit in gh.pages(f"{provider['repo']}/pulls/{provider['number']}/commits"):
            if commit["sha"] in added:
                return f"{provider['repo']} {provider['merged'][:12]}"
    return None


def step(ws: Workspace, item: dict, dry_run: bool) -> tuple[str, str]:
    """Advance one change. Returns (merged | waiting | dropped, explanation)."""
    gh = ws.gh
    landed: list[dict] = []
    for want in sorted(item["pulls"], key=lambda p: ORDER.index(p["repo"])):
        repo, number = want["repo"], want["number"]
        name = f"{repo}#{number}"
        pr = gh(f"{repo}/pulls/{number}")
        if pr["merged_at"]:
            landed.append({**want, "merged": pr["merge_commit_sha"]})
            continue
        head = pr["head"]["sha"]
        if pr["state"] != "open" or pr["draft"] or pr["base"]["ref"] != BASE:
            return "dropped", f"{name} is no longer open for {BASE}"
        if not carries(gh, repo, want["head"], head):
            return "dropped", f"{name} changed after you approved {want['head'][:8]}; it needs a new review"
        if stale := outdated_pin(gh, repo, number, landed):
            return "waiting", f"{name} must pin the merged {stale} first; a commit that only moves pins keeps the approval"
        result = gate(gh, repo, head)
        if result == "failure":
            return "dropped", f"{name} failed its gate"
        behind = gh(f"{repo}/compare/{BASE}...{head}")["behind_by"]
        if pr["mergeable"] is False:
            return "dropped", f"{name} conflicts with {BASE}"
        if behind:
            if not dry_run:
                gh(f"{repo}/pulls/{number}/update-branch", "PUT", expected_head_sha=head)
            return "waiting", f"{name} {'would be' if dry_run else 'is being'} updated to the newest {BASE}"
        if result == "pending":
            return "waiting", f"{name} waits for its gate"
        if dry_run:
            return "waiting", f"{name} would merge now"
        merged = gh(f"{repo}/pulls/{number}/merge", "PUT", merge_method="squash", sha=head)
        landed.append({**want, "merged": merged["sha"]})
        print(f"merged {name}")
    return "merged", "every pull request is merged"


def queue(ws: Workspace, dry_run: bool, wait: bool) -> int:
    approved = load(ws.state("approved.json"))
    if not approved:
        print("nothing is approved")
        return 0
    dropped = 0
    while approved:
        remaining = []
        busy: set[str] = set()
        for item in approved:
            repos = {p["repo"] for p in item["pulls"]}
            if repos & busy:  # one merge at a time per repository, or each makes the next outdated
                remaining.append(item)
                print(f"{item['branch']}: waits for the change ahead of it")
                continue
            try:
                state, why = step(ws, item, dry_run)
            except Problem as problem:
                state, why = "waiting", str(problem)
            print(f"{item['branch']}: {state}, {why}")
            if state == "waiting":
                remaining.append(item)
                busy |= repos
            dropped += state == "dropped"
        approved = remaining
        if not dry_run:
            ws.state("approved.json").write_text(json.dumps(approved, indent=2) + "\n")
        if dry_run or not wait:
            break
        if approved:
            time.sleep(60)
    if not approved and not dry_run:
        print("The queue is empty. Update the root lock once for everything that merged.")
    return 1 if dropped else 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(prog="phenix-change", description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--root")
    subs = parser.add_subparsers(dest="command", required=True)
    p = subs.add_parser("start", help="create the change's worktrees; repeat to add repositories")
    p.add_argument("branch"); p.add_argument("repos", nargs="+")
    p = subs.add_parser("status", help="branches, pull requests and gates of the changes here")
    p.add_argument("branch", nargs="?"); p.add_argument("--offline", action="store_true")
    p = subs.add_parser("nix", help="run Nix on the root with the change's worktrees as inputs")
    p.add_argument("branch"); p.add_argument("args", nargs=argparse.REMAINDER)
    p = subs.add_parser("finish", help="remove the worktrees of a merged change")
    p.add_argument("branch")
    p = subs.add_parser("review", help="numbered list of finished, independent changes")
    p.add_argument("--all", action="store_true", help="also say why the others are not ready")
    p = subs.add_parser("approve", help="record the owner's decision on the last list")
    p.add_argument("numbers", nargs="+", type=int)
    p = subs.add_parser("queue", help="merge what is approved")
    p.add_argument("--dry-run", action="store_true"); p.add_argument("--wait", action="store_true")
    args = parser.parse_args(argv)
    try:
        ws = Workspace.find(args.root)
        if args.command == "start":
            start(ws, args.branch, args.repos)
        elif args.command == "status":
            status(ws, args.branch, args.offline)
        elif args.command == "nix":
            command = nix(ws, args.branch, [a for i, a in enumerate(args.args) if not (i == 0 and a == "--")])
            return subprocess.run(command, cwd=ws.root).returncode
        elif args.command == "finish":
            finish(ws, args.branch)
        elif args.command == "review":
            review(ws)
        elif args.command == "approve":
            approve(ws, args.numbers)
        elif args.command == "queue":
            return queue(ws, args.dry_run, args.wait)
    except Problem as problem:
        print(f"error: {problem}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
