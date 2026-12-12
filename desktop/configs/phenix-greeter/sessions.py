"""Read the NixOS-installed Wayland session catalog and exec a selected session."""

import json
import os
from pathlib import Path
import shutil
import sys

from gi.repository import GLib

GROUP = "Desktop Entry"


def session_entries(directory):
    for path in sorted(directory.glob("*.desktop")):
        try:
            entry = GLib.KeyFile()
            entry.load_from_file(str(path), GLib.KeyFileFlags.NONE)
            keys, _ = entry.get_keys(GROUP)
            if any(
                key in keys and entry.get_boolean(GROUP, key)
                for key in ("Hidden", "NoDisplay")
            ):
                continue
            if entry.get_string(GROUP, "Type") != "Application":
                continue
            if "TryExec" in keys and not shutil.which(
                entry.get_string(GROUP, "TryExec")
            ):
                continue
            # Sessions take no document or URL arguments. Reject field codes
            # rather than silently launching an altered command.
            command = entry.get_string(GROUP, "Exec")
            if "%" in command.replace("%%", ""):
                continue
            ok, argv = GLib.shell_parse_argv(command.replace("%%", "%"))
            if not ok or not argv or not shutil.which(argv[0]):
                continue
            name = entry.get_locale_string(GROUP, "Name", None)
            desktop = (
                entry.get_string_list(GROUP, "DesktopNames")
                if "DesktopNames" in keys
                else []
            )
            yield path.stem, name, argv, ":".join(desktop)
        except (GLib.Error, OSError):
            continue


def main():
    directory = Path(sys.argv[2])
    if not directory.is_absolute():
        raise SystemExit("Expected an absolute session directory")
    entries = list(session_entries(directory))
    if sys.argv[1] == "list" and len(sys.argv) == 3:
        print(json.dumps([{"id": key, "name": label} for key, label, _, _ in entries]))
        return
    if sys.argv[1] == "launch" and len(sys.argv) == 4:
        requested = sys.argv[3]
        for key, _, argv, desktop in entries:
            if not requested or key == requested:
                env = dict(os.environ, XDG_SESSION_DESKTOP=key)
                if desktop:
                    env["XDG_CURRENT_DESKTOP"] = desktop
                os.execvpe(argv[0], argv, env)
        raise SystemExit("The selected session is no longer available")
    raise SystemExit("Expected list or launch")


if __name__ == "__main__":
    main()
