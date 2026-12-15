#!/usr/bin/env python3
"""Exercise shared auth UI without a compositor or authentication daemon."""

import argparse
import os
from pathlib import Path
import shutil
import subprocess
import tempfile


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--qmltestrunner", default="qmltestrunner")
    args = parser.parse_args()
    here = Path(__file__).resolve().parent
    with tempfile.TemporaryDirectory(prefix="phenix-auth-components-") as directory:
        root = Path(directory)
        components = root / "components"
        tests = components / "tests"
        tests.mkdir(parents=True)
        shutil.copytree(here.parents[1] / "style/Phenix/Style", root / "style/Phenix/Style")
        for name in (
            "AuthSidebar", "AuthPowerRow", "AuthInputStatus", "SessionConfirmation", "FilterComboBox", "PlainTextField",
            "PasswordField", "FieldEndSurface", "PlainButton", "LockSessionIconButton",
            "JoinedSurface", "JoinedRow", "ClockFormat",
        ):
            shutil.copyfile(here.parent / f"{name}.qml", components / f"{name}.qml")
        # Only the OS icon provider is stubbed. All action, layout and focus
        # behavior comes from the same QML used by the greeter and locker.
        glyph = (here.parent / "SessionActionIcon.qml").read_text().replace("import Quickshell\n", "")
        glyph = "\n".join(
            '    readonly property string themedIcon: ""' if "readonly property string themedIcon:" in line else line
            for line in glyph.splitlines()
        )
        (components / "SessionActionIcon.qml").write_text(glyph + "\n")
        launcher_logic = root / "launcher" / "logic"
        launcher_logic.mkdir(parents=True)
        for name in ("LauncherKeyRouter.qml", "DebugLogger.js"):
            shutil.copyfile(here.parents[1] / "launcher/logic" / name, launcher_logic / name)
        for name in ("AuthSidebar", "ClockFormat", "FilterComboBox", "PasswordField", "IntentBinding", "LauncherKeyRouter"):
            shutil.copyfile(here / f"tst_{name}.qml", tests / f"tst_{name}.qml")
        subprocess.run(
            [args.qmltestrunner, "-input", str(tests)],
            check=True,
            env=dict(os.environ, QT_QPA_PLATFORM="offscreen", QT_QUICK_BACKEND="software"),
        )


if __name__ == "__main__":
    main()
