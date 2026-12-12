"""Exercise the packaged Desktop Entry catalog and launcher with isolated XDG data."""
import json
import os
from pathlib import Path
import selectors
import subprocess
import sys
import tempfile
import time


def read_snapshot(watcher):
    with selectors.DefaultSelector() as selector:
        selector.register(watcher.stdout, selectors.EVENT_READ)
        if not selector.select(10):
            raise AssertionError("Desktop catalog did not publish an update")
        return {entry["id"]: entry for entry in json.loads(watcher.stdout.readline())}


def main(binary):
    with tempfile.TemporaryDirectory(prefix="phenix-desktop-spec-") as work:
        root = Path(work)
        user = root / "home" / "applications"
        system = root / "system" / "applications"
        system.mkdir(parents=True)
        user.mkdir(parents=True)
        results = root / "exec-output"
        log_args = root / "log-args"
        log_args.write_text('#!/bin/sh\nprintf "%s\\n" "$@" > "$PHENIX_TEST_OUTPUT"\n')
        log_args.chmod(0o755)
        env = os.environ | {
            "XDG_CURRENT_DESKTOP": "Hyprland:Phenix",
            "XDG_DATA_HOME": str(user.parent),
            "XDG_DATA_DIRS": str(system.parent),
            "XDG_CONFIG_HOME": str(root / "config"),
            "PHENIX_TEST_OUTPUT": str(results),
        }

        def entry(base, filename, name, extra="", exec_line="/bin/true"):
            file = base / (filename + ".desktop")
            file.parent.mkdir(parents=True, exist_ok=True)
            file.write_text(f"[Desktop Entry]\nType=Application\nName={name}\nExec={exec_line}\n{extra}")

        entry(system, "ordinary", "Example tool")
        entry(system, "shown", "Phenix extension", "OnlyShowIn=Phenix;\n")
        entry(system, "kde-only", "Different desktop", "OnlyShowIn=KDE;\n")
        entry(system, "excluded", "Excluded desktop", "NotShowIn=Hyprland;\n")
        entry(system, "missing", "Missing executable", f"TryExec={root / 'nonexistent'}\n")
        entry(system, "invisible", "Not for menus", "NoDisplay=true\n")
        entry(system, "masked", "System app")
        (user / "masked.desktop").write_text("[Desktop Entry]\nHidden=true\n")
        entry(system, "override", "System label")
        entry(user, "override", "User label")
        entry(
            system, "vendor/sample", 'Test "App"',
            """Icon=test-icon
Keywords=layout;drawing;
Actions=open;run;
[Desktop Action open]
Name=Special Open
Exec="%s" open
[Desktop Action run]
Name=Special Run
Exec="%s" run
""" % (log_args, log_args),
            f'"{log_args}" %c %i %k %U',
        )

        def cmd(*args, **kwargs):
            return subprocess.run([binary, *args], env=env, text=True, capture_output=True, **kwargs)

        found = {row["id"]: row for row in json.loads(cmd("--list", check=True).stdout)}
        assert set(found) == {"ordinary.desktop", "shown.desktop", "override.desktop", "vendor-sample.desktop"}, found
        assert found["override.desktop"]["name"] == "User label"
        nested = found["vendor-sample.desktop"]
        assert nested["name"] == 'Test "App"'
        assert nested["keywords"] == ["layout", "drawing"]
        assert nested["actions"] == [{"id": "open", "name": "Special Open"}, {"id": "run", "name": "Special Run"}]

        def launch(expected, *action):
            results.unlink(missing_ok=True)
            cmd("vendor-sample.desktop", *action, check=True)
            for _ in range(80):
                if results.is_file() and results.read_text().splitlines() == expected:
                    return
                time.sleep(0.05)
            raise AssertionError(f"Launch sent unexpected arguments: {results.read_text() if results.exists() else 'nothing'}")

        launch(['Test "App"', "--icon", "test-icon", str(system / "vendor/sample.desktop")])
        launch(["open"], "open")
        launch(["run"], "run")
        assert cmd("vendor-sample.desktop", "undeclared").returncode == 1
        assert cmd("missing.desktop").returncode == 1

        with subprocess.Popen([binary, "--watch"], env=env, stdout=subprocess.PIPE) as watcher:
            try:
                assert read_snapshot(watcher) == found
                entry(user, "new-app", "Installed while Phenix runs")
                assert "new-app.desktop" in read_snapshot(watcher)
                (user / "new-app.desktop").unlink()
                assert "new-app.desktop" not in read_snapshot(watcher)
            finally:
                watcher.terminate()

        if os.environ.get("PHENIX_TEST_DESKTOP_DBUS") == "1":
            activation_log = root / "activation-output"
            entry(user, "org.example.PhenixTest", "D-Bus application",
                  "DBusActivatable=true\nActions=open;\n[Desktop Action open]\n"
                  f"Name=Open via D-Bus\nExec={log_args} unwanted-fallback\n",
                  f"{log_args} unwanted-fallback")

            with subprocess.Popen([sys.executable, Path(__file__).with_name("desktop-activation-fixture.py"),
                                   activation_log], env=env, stdout=subprocess.PIPE) as fixture:
                try:
                    with selectors.DefaultSelector() as selector:
                        selector.register(fixture.stdout, selectors.EVENT_READ)
                        assert selector.select(10) and fixture.stdout.readline().strip() == b"ready"
                    results.unlink(missing_ok=True)
                    for args, expected in (([], "Activate"), (["open"], "ActivateAction:open")):
                        activation_log.unlink(missing_ok=True)
                        cmd("org.example.PhenixTest.desktop", *args, check=True)
                        for _ in range(80):
                            if activation_log.is_file() and activation_log.read_text() == expected:
                                break
                            time.sleep(0.05)
                        else:
                            raise AssertionError("Desktop Entry was not activated via D-Bus: " + expected)
                    assert not results.exists(), "Desktop Entry incorrectly used Exec fallback"
                finally:
                    fixture.terminate()
            print("D-Bus Activate and ActivateAction passed on isolated bus")

    print("Desktop Entries: visibility, XDG override, field codes, actions, and live catalog updates passed")


if __name__ == "__main__":
    main(str(Path(sys.argv[1]).resolve()))
