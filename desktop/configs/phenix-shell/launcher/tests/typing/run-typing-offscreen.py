#!/usr/bin/env python3
"""Replay Qt key events through Phenix Shell's TextField and search controller."""
import argparse
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent


def run(shell, runner):
    with tempfile.TemporaryDirectory(prefix="phenix-typing-") as workdir:
        work = Path(workdir)
        launcher = work / "qs" / "launcher"
        shutil.copytree(shell / "launcher", launcher)
        shutil.copytree(HERE / "Quickshell", work / "Quickshell")
        shutil.copytree(HERE / "fixture-services", work / "qs" / "services")

        # Quickshell's native imports resolve .qml singleton files; plain Qt
        # instead uses normal directory imports and explicit qmldir entries.
        for directory in {p.parent for p in launcher.rglob("*.qml")}:
            singleton_entries = []
            for path in sorted(directory.glob("*.qml")):
                content = path.read_text()
                if "pragma Singleton" in content:
                    singleton_entries.append(f"singleton {path.stem} 1.0 {path.name}")
                content = re.sub(r'^import "[^"]+\.qml"\n', "", content, flags=re.MULTILINE)
                # Qt 6.8 tokenizes this name as a reserved word. Rename only
                # the private trace helper in this temporary compatibility copy.
                content = content.replace("DecisionTrace.final(", "DecisionTrace.traceFinal(")
                if path.name == "DecisionTrace.qml":
                    content = re.sub(r"\bfinal\(", "traceFinal(", content)
                path.write_text(content)
            if singleton_entries:
                qmldir = directory / "qmldir"
                current = qmldir.read_text() if qmldir.is_file() else ""
                registered = set(re.findall(r"^singleton (\S+)", current, flags=re.MULTILINE))
                entries = [e for e in singleton_entries if e.split()[1] not in registered]
                qmldir.write_text("\n".join(filter(None, [current.rstrip(), *entries])) + "\n")

        source = (shell / "launcher" / "Launcher.qml").read_text()
        match = re.search(r'^([ ]*)TextField \{\n\1[ ]+id: input\b', source, re.MULTILINE)
        if not match:
            raise RuntimeError("Launcher TextField ID changed; update the test fixture")
        end = source.index("\n" + match[1] + "}\n", match.end()) + len(match[1]) + 3
        code = (HERE / "tst_LauncherTyping.qml.in").read_text().replace(
            "@@LAUNCHER_INPUT@@", source[match.start():end])
        test = work / "tst_LauncherTyping.qml"
        test.write_text(code)
        env = os.environ | {"XDG_CACHE_HOME": str(work / "cache"),
                            "QT_QPA_PLATFORM": "offscreen", "QT_QUICK_BACKEND": "software"}
        return subprocess.run([runner, "-import", str(work), "-input", str(test)],
                              cwd=work, env=env, check=False).returncode


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("shell", type=Path, help="directory containing launcher/Launcher.qml")
    parser.add_argument("--qmltestrunner", default="qmltestrunner")
    args = parser.parse_args()
    raise SystemExit(run(args.shell.resolve(), args.qmltestrunner))
