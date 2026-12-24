#!/usr/bin/env python3
"""Run the flake checks a change affects, spread over a few runners.

A check is a Nix derivation, and its path is a hash of everything it is built
from. A path that passed once has nothing left to test. The runs keep the paths
that passed (see .github/workflows/ci.yml), and `plan` leaves those out.

  plan                  pick the checks that have not passed, grouped by runner
  run GROUP             build one group and record what passed
  gate FILE...          fail unless every check has passed; write the new record
"""

import json
import os
import re
import subprocess
import sys
from pathlib import Path

SYSTEM = "x86_64-linux"
PLAN = Path("plan.json")
RECORD = Path("passed.json")
# Paths kept in the record. One run adds at most one per check.
KEEP = 5000

# Checks that share large dependencies belong together, because a runner builds
# those once. The first match wins; anything else runs in a group of its own.
GROUPS = {
    # Compiles the whole agent again without default features.
    "agent-features": r"agent-no-default",
    "agent-tests": r"agent-(integration|clippy|derived|storage)",
    "agent": r"agent-",
    "canvas": r"canvas-",
    "desktop": r"(desktop|qt|plugin-lib)-",
    "editor": r"editor-",
}


def group_of(check):
    return next((g for g, pattern in GROUPS.items() if re.match(pattern, check)), "other")


def read(path):
    path = Path(path)
    return json.loads(path.read_text()) if path.exists() else []


def output(name, value):
    if target := os.environ.get("GITHUB_OUTPUT"):
        with open(target, "a") as file:
            file.write(f"{name}={value}\n")


def summarize(text):
    print(text)
    if target := os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(target, "a") as file:
            file.write(text + "\n")


def plan(records):
    checks = json.loads(
        subprocess.check_output(
            ["nix", "eval", "--json", f".#checks.{SYSTEM}"]
            + ["--apply", "builtins.mapAttrs (_: check: check.drvPath)"]
        )
    )
    passed = {path for record in records for path in read(record)}
    groups = {}
    for check, path in checks.items():
        if path not in passed:
            groups.setdefault(group_of(check), []).append(check)
    PLAN.write_text(json.dumps({"checks": checks, "groups": groups}))
    output("groups", json.dumps(list(groups)))
    pending = sum(map(len, groups.values()))
    summarize(f"{pending} of {len(checks)} checks to run, {len(checks) - pending} unchanged.")
    for name, members in groups.items():
        summarize(f"- {name}: {', '.join(members)}")


def run(group):
    data = json.loads(PLAN.read_text())
    members = data["groups"][group]
    build = subprocess.run(
        ["nix", "build", "--keep-going", "--no-link", "--print-build-logs"]
        + [f".#checks.{SYSTEM}.{check}" for check in members]
    )
    passed, failed = [], []
    for check in members:
        path = data["checks"][check]
        built = subprocess.run(["nix", "path-info", f"{path}^*"], capture_output=True)
        (failed if built.returncode else passed).append(check)
    Path(f"passed-{group}.json").write_text(json.dumps([data["checks"][c] for c in passed]))
    summarize(f"{group}: {len(passed)} passed" + "".join(f"\n- failed: {c}" for c in failed))
    sys.exit(bool(build.returncode or failed))


def gate(records):
    checks = json.loads(PLAN.read_text())["checks"]
    paths = list(dict.fromkeys(path for record in records for path in read(record)))
    RECORD.write_text(json.dumps(paths[-KEEP:]))
    missing = [check for check, path in checks.items() if path not in paths]
    summarize(f"{len(checks) - len(missing)} of {len(checks)} checks passed.")
    for check in missing:
        summarize(f"- not passed: {check}")
    sys.exit(bool(missing))


if __name__ == "__main__":
    match sys.argv[1:]:
        case ["plan", *records]:
            plan(records)
        case ["run", group]:
            run(group)
        case ["gate", *records]:
            gate(records)
        case _:
            sys.exit(__doc__)
