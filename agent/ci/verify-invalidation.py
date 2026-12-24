#!/usr/bin/env python3
"""Probe actual check derivation paths in an isolated, disposable source copy."""
import json
from pathlib import Path
import shutil
import subprocess
import tempfile


root = Path(__file__).resolve().parents[2]


def inventory(path):
    checks = json.loads(subprocess.check_output([
        "nix", "eval", "--json", f"path:{path}#checks.x86_64-linux",
        "--apply", "checks: builtins.mapAttrs (_: value: value.drvPath) checks",
    ], text=True))
    return {name.removeprefix("agent-"): value for name, value in checks.items() if name.startswith("agent-")}


with tempfile.TemporaryDirectory(prefix="phenix-invalidation-") as temp:
    source = Path(temp) / "source"
    shutil.copytree(root, source, ignore=shutil.ignore_patterns(".git", "target"))
    baseline = inventory(source)
    for relative, unchanged, changed in [
        ("docs/infrastructure.md", set(baseline) - {"docs"}, {"docs"}),
        ("packages/phenix-storage/src/lib.rs", {"graph"}, {"storage", "clippy", "format"}),
        ("packages/phenix-graphs/src/lib.rs", {"storage"}, {"graph", "kernel", "clippy", "format"}),
        ("packages/phenix-schema/src/lib.rs", set(), {"storage", "graph", "kernel", "integration", "clippy", "format", "kernel-smoke"}),
    ]:
        path = source / "agent" / relative
        original = path.read_bytes()
        try:
            path.write_bytes(original + b"\n// invalidation probe\n")
            current = inventory(source)
            actual = {name for name in baseline if baseline[name] != current[name]}
            assert not (actual & unchanged), (relative, "unexpected rebuild", actual & unchanged)
            assert changed <= actual, (relative, "missing rebuild", changed - actual)
            print(f"{relative}: changed {', '.join(sorted(actual)) or 'none'}")
        finally:
            path.write_bytes(original)
